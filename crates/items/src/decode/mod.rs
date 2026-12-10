mod references;
mod structure;

use calcite_codec::{self as codec, DataResult, Either, either};
use calcite_java::float_to_string;
use calcite_nbt::Tag;

use crate::schema::{Check, FloatRange, Schema, StringRule};
use crate::value::Value;
use crate::{numbers, patch, text};

pub use references::{identifier, lookup_built_in};
pub use structure::{map_entries, pair};

pub trait Context {
    fn text<'a>(&self, tag: &'a Tag) -> DataResult<'a, Tag>;
    fn snbt(&self, text: &str) -> Result<Tag, String>;
}

pub struct Stored;

impl Context for Stored {
    fn text<'a>(&self, tag: &'a Tag) -> DataResult<'a, Tag> {
        text::stored(tag)
    }

    fn snbt(&self, text: &str) -> Result<Tag, String> {
        text::parse_snbt(text)
    }
}

pub fn decode<'a>(context: &dyn Context, schema: &Schema, tag: &'a Tag) -> DataResult<'a, Value> {
    match schema {
        Schema::Unit => codec::map(tag).map(|_| Value::Unit),
        Schema::Bool => codec::boolean(tag).map(Value::Bool),
        Schema::Int { min, max, check, .. } => int(tag, *min, *max, *check),
        Schema::UnsignedByte => number(tag, numbers::byte).map(|value| Value::Int(i32::from(value as u8))),
        Schema::Long => number(tag, numbers::long).map(Value::Long),
        Schema::Float(range) => float(tag, range.as_ref()),
        Schema::Double => number(tag, numbers::double).map(Value::Double),
        Schema::String { max, rule } => string(tag, *max, *rule),
        Schema::Identifier => identifier(tag).map(Value::String),
        Schema::Text => context.text(tag).map(Value::Nbt),
        Schema::Compound { flattened_first } => compound(context, tag, *flattened_first).map(Value::Nbt),
        Schema::Ints { len, .. } => ints(tag, *len),
        Schema::Item => references::item(tag),
        Schema::Reference { registry, .. } => references::reference(registry, tag),
        Schema::Holder { registry, inline } => references::holder(context, registry, inline, tag),
        Schema::HolderSet { registry } => references::holder_set(registry, tag),
        Schema::Enum(names, _) => enumerated(names, tag),
        Schema::List(shape) => structure::list(context, shape, tag),
        Schema::CompactList(shape) => structure::compact_list(context, shape, tag),
        Schema::Map { key, value } => structure::map(context, key, value, tag),
        Schema::Record(fields) => structure::record(context, fields, tag),
        Schema::Either {
            first,
            second,
            tagged,
        } => structure::alternatives(context, first, second, *tagged, tag),
        Schema::Legacy { legacy, inner } => structure::alternatives(context, legacy, inner, false, tag),
        Schema::Checked { inner, check } => decode(context, inner, tag).flat_map(|value| match check(&value) {
            Ok(()) => DataResult::Success(value),
            Err(message) => DataResult::error(move || message),
        }),
        Schema::Lift { inner, into } => decode(context, inner, tag).flat_map(|value| match into(value) {
            Ok(value) => DataResult::Success(value),
            Err(message) => DataResult::error(move || message),
        }),
        Schema::Dispatch { key, by, cases } => structure::dispatch(context, key, *by, cases, tag),
        Schema::Components { exact } => patch::decode(context, tag, *exact),
        Schema::Custom(custom) => custom.decode(context, tag),
    }
}

fn number<T>(tag: &Tag, read: fn(&Tag) -> Option<T>) -> DataResult<'_, T> {
    codec::number(tag).flat_map(|_| match read(tag) {
        Some(value) => DataResult::Success(value),
        None => DataResult::fixed("Not a number"),
    })
}

fn int(tag: &Tag, min: i32, max: i32, check: Check) -> DataResult<'_, Value> {
    codec::int(tag).flat_map(|value| {
        if (min..=max).contains(&value) {
            DataResult::Success(Value::Int(value))
        } else {
            DataResult::error(move || out_of_range(check, &min.to_string(), &max.to_string(), &value.to_string()))
        }
    })
}

fn float<'a>(tag: &'a Tag, range: Option<&FloatRange>) -> DataResult<'a, Value> {
    let range = range.copied();
    codec::float(tag).flat_map(move |value| match range {
        Some(range) if !numbers::in_range(value, &range) => DataResult::error(move || {
            out_of_range(
                range.check,
                &float_to_string(range.min),
                &float_to_string(range.max),
                &float_to_string(value),
            )
        }),
        _ => DataResult::Success(Value::Float(value)),
    })
}

fn out_of_range(check: Check, min: &str, max: &str, value: &str) -> String {
    match check {
        Check::Within => format!("Value must be within range [{min};{max}]: {value}"),
        Check::NonNegative => format!("Value must be non-negative: {value}"),
        Check::Positive => format!("Value must be positive: {value}"),
        Check::Outside => format!("Value {value} outside of range [{min}:{max}]"),
    }
}

fn string(tag: &Tag, max: usize, rule: StringRule) -> DataResult<'_, Value> {
    codec::string(tag).flat_map(move |text| {
        let length = text.encode_utf16().count();
        if max != usize::MAX && length > max {
            return DataResult::error(move || {
                format!("String \"{text}\" is too long: {length}, expected range [0-{max}]")
            });
        }
        if rule == StringRule::PlayerName && !text.bytes().all(|byte| (33..=126).contains(&byte)) {
            return DataResult::error(move || format!("Player name contained disallowed characters: '{text}'"));
        }
        DataResult::Success(Value::String(text))
    })
}

pub fn compound<'a>(context: &dyn Context, tag: &'a Tag, flattened_first: bool) -> DataResult<'a, Tag> {
    let tag_form = || match tag {
        Tag::Compound(_) if codec::json_nbt::active() => DataResult::Success(tag.clone().into_java_order()),
        Tag::Compound(_) => DataResult::Success(tag.clone()),
        other => DataResult::error(move || format!("Not a compound tag: {other}")),
    };
    let flattened = || {
        codec::string(tag).flat_map(|text| match context.snbt(&text) {
            Ok(parsed @ Tag::Compound(_)) => DataResult::Success(parsed),
            Ok(parsed) => DataResult::error(move || format!("Expected compound tag, got {parsed}")),
            Err(message) => DataResult::error(move || message),
        })
    };
    if flattened_first {
        either(flattened(), tag_form).map(Either::unwrap)
    } else {
        either(tag_form(), flattened).map(Either::unwrap)
    }
}

fn ints(tag: &Tag, len: usize) -> DataResult<'_, Value> {
    codec::int_stream(tag).flat_map(move |ints| {
        let values = |ints: &[i32]| Value::List(ints.iter().map(|value| Value::Int(*value)).collect());
        if ints.len() == len {
            return DataResult::Success(values(&ints));
        }
        let message = move || format!("Input is not a list of {len} ints");
        if ints.len() >= len {
            DataResult::Error(calcite_codec::Message::new(message), Some(values(&ints[..len])))
        } else {
            DataResult::error(message)
        }
    })
}

fn enumerated<'a>(names: &'static [(&'static str, i32)], tag: &'a Tag) -> DataResult<'a, Value> {
    codec::string(tag).flat_map(move |name| match names.iter().position(|(candidate, _)| *candidate == name) {
        Some(index) => DataResult::Success(Value::Enum(index as u16)),
        None => DataResult::error(move || format!("Unknown element name: {name}")),
    })
}
