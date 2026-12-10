use calcite_nbt::{Compound, Tag};

use crate::json_nbt::{self, Kind};
use crate::result::{DataResult, Message};

const LIST_TOO_SMALL: &str = "List must have contents";
const UUID_INTS: usize = 4;

#[derive(Clone, Copy, Debug)]
pub enum Number {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
}

impl Number {
    pub fn int_value(self) -> i32 {
        match self {
            Number::Byte(value) => i32::from(value),
            Number::Short(value) => i32::from(value),
            Number::Int(value) => value,
            Number::Long(value) => value as i32,
            Number::Float(value) => value as i32,
            Number::Double(value) => value as i32,
        }
    }

    pub fn long_value(self) -> i64 {
        match self {
            Number::Byte(value) => i64::from(value),
            Number::Short(value) => i64::from(value),
            Number::Int(value) => i64::from(value),
            Number::Long(value) => value,
            Number::Float(value) => value as i64,
            Number::Double(value) => value as i64,
        }
    }

    pub fn float_value(self) -> f32 {
        match self {
            Number::Byte(value) => f32::from(value),
            Number::Short(value) => f32::from(value),
            Number::Int(value) => value as f32,
            Number::Long(value) => value as f32,
            Number::Float(value) => value,
            Number::Double(value) => value as f32,
        }
    }

    pub fn double_value(self) -> f64 {
        match self {
            Number::Byte(value) => f64::from(value),
            Number::Short(value) => f64::from(value),
            Number::Int(value) => f64::from(value),
            Number::Long(value) => value as f64,
            Number::Float(value) => f64::from(value),
            Number::Double(value) => value,
        }
    }
}

pub fn as_number(tag: &Tag) -> Option<Number> {
    match *tag {
        Tag::Byte(value) => Some(Number::Byte(value)),
        Tag::Short(value) => Some(Number::Short(value)),
        Tag::Int(value) => Some(Number::Int(value)),
        Tag::Long(value) => Some(Number::Long(value)),
        Tag::Float(value) => Some(Number::Float(value)),
        Tag::Double(value) => Some(Number::Double(value)),
        _ => None,
    }
}

pub fn number(tag: &Tag) -> DataResult<'_, Number> {
    match (as_number(tag), json_nbt::node(tag)) {
        (Some(number), None) => DataResult::Success(number),
        (Some(number), Some(node)) if node.kind != Kind::Bool => DataResult::Success(number),
        (_, Some(node)) => DataResult::error(move || format!("Not a number: {}", node.text)),
        (None, None) => DataResult::fixed("Not a number"),
    }
}

pub fn int(tag: &Tag) -> DataResult<'_, i32> {
    number(tag).map(Number::int_value)
}

pub fn long(tag: &Tag) -> DataResult<'_, i64> {
    number(tag).map(Number::long_value)
}

pub fn float(tag: &Tag) -> DataResult<'_, f32> {
    number(tag).map(Number::float_value)
}

pub fn boolean(tag: &Tag) -> DataResult<'_, bool> {
    match json_nbt::node(tag) {
        None => number(tag).map(|number| number.double_value() != 0.0),
        Some(node) if node.kind == Kind::Bool => DataResult::Success(matches!(tag, Tag::Byte(1))),
        Some(node) => DataResult::error(move || format!("Not a boolean: {}", node.text)),
    }
}

pub fn string(tag: &Tag) -> DataResult<'_, String> {
    match (tag, json_nbt::node(tag)) {
        (Tag::String(value), _) => DataResult::Success(value.clone()),
        (_, Some(node)) => DataResult::error(move || format!("Not a string: {}", node.text)),
        (_, None) => DataResult::fixed("Not a string"),
    }
}

pub fn enum_name<'a>(tag: &'a Tag, names: &[&str]) -> DataResult<'a, usize> {
    let position = names.iter().position(|known| matches!(tag, Tag::String(name) if name == known));
    match position {
        Some(index) => DataResult::Success(index),
        None => string(tag).flat_map(|name| DataResult::error(move || format!("Unknown element name: {name}"))),
    }
}

pub fn map(tag: &Tag) -> DataResult<'_, &Compound> {
    match (tag, json_nbt::node(tag)) {
        (_, Some(node)) if node.kind == Kind::Null => DataResult::error(move || format!("Not a JSON object: {}", node.text)),
        (Tag::Compound(compound), _) => DataResult::Success(compound),
        (_, Some(node)) => DataResult::error(move || format!("Not a JSON object: {}", node.text)),
        (other, None) => DataResult::error(move || format!("Not a map: {other}")),
    }
}

pub fn not_a_list<T>(tag: &Tag) -> DataResult<'_, T> {
    match json_nbt::node(tag) {
        Some(node) => DataResult::error(move || format!("Not a json array: {}", node.text)),
        None => DataResult::error(move || format!("Not a list: {tag}")),
    }
}

pub fn field<'a, T>(
    map: &'a Compound,
    name: &'static str,
    decode: impl FnOnce(&'a Tag) -> DataResult<'a, T>,
) -> DataResult<'a, T> {
    match map.get(name) {
        Some(value) => decode(value),
        None if json_nbt::active() => {
            let shown = json_nbt::shown_compound(map);
            DataResult::error(move || format!("No key {name} in MapLike[{shown}]"))
        }
        None => DataResult::error(move || format!("No key {name} in MapLike[{map}]")),
    }
}

pub fn optional_field<'a, T>(
    map: &'a Compound,
    name: &str,
    decode: impl FnOnce(&'a Tag) -> DataResult<'a, T>,
) -> DataResult<'a, Option<T>> {
    match map.get(name) {
        None => DataResult::Success(None),
        Some(value) => match decode(value) {
            DataResult::Success(value) => DataResult::Success(Some(value)),
            DataResult::Error(message, partial) => DataResult::Error(message, Some(partial)),
        },
    }
}

pub fn lenient_optional_field<'a, T>(
    map: &'a Compound,
    name: &str,
    decode: impl FnOnce(&'a Tag) -> DataResult<'a, T>,
) -> DataResult<'a, Option<T>> {
    match map.get(name).map(decode) {
        Some(DataResult::Success(value)) => DataResult::Success(Some(value)),
        _ => DataResult::Success(None),
    }
}

pub fn list<'a, T>(tag: &'a Tag, mut element: impl for<'b> FnMut(&'b Tag) -> DataResult<'b, T>) -> DataResult<'a, Vec<T>> {
    let mut decoded = Vec::new();
    let mut messages: Vec<Message<'a>> = Vec::new();
    let mut accept = |result: DataResult<'a, T>| match result {
        DataResult::Success(value) => decoded.push(value),
        DataResult::Error(message, partial) => {
            messages.push(message);
            decoded.extend(partial);
        }
    };
    match tag {
        Tag::List(values) => values.iter().for_each(|value| accept(element(value))),
        Tag::ByteArray(values) => values.iter().for_each(|value| accept(element(&Tag::Byte(*value)).detach())),
        Tag::IntArray(values) => values.iter().for_each(|value| accept(element(&Tag::Int(*value)).detach())),
        Tag::LongArray(values) => values.iter().for_each(|value| accept(element(&Tag::Long(*value)).detach())),
        other => return not_a_list(other),
    }
    match messages.into_iter().rev().reduce(Message::append) {
        None => DataResult::Success(decoded),
        Some(message) => DataResult::Error(message, Some(decoded)),
    }
}

pub fn non_empty<'a, T>(result: DataResult<'a, Vec<T>>) -> DataResult<'a, Vec<T>> {
    result.flat_map(|values| {
        if values.is_empty() {
            DataResult::fixed(LIST_TOO_SMALL)
        } else {
            DataResult::Success(values)
        }
    })
}

pub fn int_stream(tag: &Tag) -> DataResult<'_, Vec<i32>> {
    if json_nbt::active() {
        return json_int_stream(tag);
    }
    let elements: Vec<&Tag> = match tag {
        Tag::IntArray(values) => return DataResult::Success(values.clone()),
        Tag::List(values) => values.iter().collect(),
        Tag::ByteArray(values) => return DataResult::Success(values.iter().map(|value| i32::from(*value)).collect()),
        Tag::LongArray(values) => return DataResult::Success(values.iter().map(|value| *value as i32).collect()),
        _ => return DataResult::fixed("Not a list"),
    };
    let numbers: Option<Vec<i32>> = elements
        .into_iter()
        .map(|element| as_number(element).map(Number::int_value))
        .collect();
    match numbers {
        Some(numbers) => DataResult::Success(numbers),
        None => DataResult::error(move || format!("Some elements are not ints: {tag}")),
    }
}

pub fn fixed_ints<const SIZE: usize>(tag: &Tag) -> DataResult<'_, [i32; SIZE]> {
    int_stream(tag).flat_map(|ints| {
        let head = ints.get(..SIZE).map(|head| <[i32; SIZE]>::try_from(head).expect("the slice has SIZE ints"));
        let message = || Message::new(|| format!("Input is not a list of {SIZE} ints"));
        match head {
            Some(head) if ints.len() == SIZE => DataResult::Success(head),
            head => DataResult::Error(message(), head),
        }
    })
}

pub fn uuid(tag: &Tag) -> DataResult<'_, u128> {
    fixed_ints::<UUID_INTS>(tag).map(|ints| ints.iter().fold(0u128, |uuid, part| uuid << 32 | u128::from(*part as u32)))
}

fn json_int_stream(tag: &Tag) -> DataResult<'_, Vec<i32>> {
    let Tag::List(elements) = tag else {
        return not_a_list(tag);
    };
    match elements.iter().map(|element| number(element).into_result().ok().map(Number::int_value)).collect() {
        Some(numbers) => DataResult::Success(numbers),
        None => {
            let shown = json_nbt::shown(tag);
            DataResult::error(move || format!("Some elements are not ints: {shown}"))
        }
    }
}
