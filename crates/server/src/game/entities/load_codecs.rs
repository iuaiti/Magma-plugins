use calcite_codec::{self as codec, DataResult, Either, Message, either};
use calcite_data::{entity_type_id, identifier};
use calcite_nbt::{Compound, Tag};
use calcite_items::Context;

use crate::game::commands::CommandItems;

const MAX_TAGS: usize = 1024;
const ENTITY_TYPES: &str = "minecraft:entity_type";

pub fn fixed<'a, T: Copy + Default, const N: usize>(values: Vec<T>) -> DataResult<'a, [T; N]> {
    let mut fixed = [T::default(); N];
    if values.len() == N {
        fixed.copy_from_slice(&values);
        return DataResult::Success(fixed);
    }
    let message = Message::new(|| format!("Input is not a list of {N} elements"));
    if values.len() < N {
        return DataResult::Error(message, None);
    }
    fixed.copy_from_slice(&values[..N]);
    DataResult::Error(message, Some(fixed))
}

pub fn vector(tag: &Tag) -> DataResult<'_, [f64; 3]> {
    codec::list(tag, |element| codec::number(element).map(codec::Number::double_value)).flat_map(fixed)
}

pub fn rotation(tag: &Tag) -> DataResult<'_, [f32; 2]> {
    codec::list(tag, codec::float).flat_map(fixed)
}

fn fixed_ints<const N: usize>(tag: &Tag) -> DataResult<'_, [i32; N]> {
    codec::int_stream(tag).flat_map(|ints| {
        let mut fixed = [0; N];
        if ints.len() == N {
            fixed.copy_from_slice(&ints);
            return DataResult::Success(fixed);
        }
        let message = Message::new(|| format!("Input is not a list of {N} ints"));
        if ints.len() < N {
            return DataResult::Error(message, None);
        }
        fixed.copy_from_slice(&ints[..N]);
        DataResult::Error(message, Some(fixed))
    })
}

pub fn uuid(tag: &Tag) -> DataResult<'_, u128> {
    fixed_ints::<4>(tag).map(|ints| ints.iter().fold(0, |uuid, &part| uuid << 32 | u128::from(part as u32)))
}

pub fn block_pos(tag: &Tag) -> DataResult<'_, [i32; 3]> {
    fixed_ints(tag)
}

pub fn named<'a>(tag: &'a Tag, names: &[&str]) -> DataResult<'a, usize> {
    codec::string(tag).flat_map(|name| match names.iter().position(|candidate| *candidate == name) {
        Some(index) => DataResult::Success(index),
        None => DataResult::error(move || format!("Unknown element name: {name}")),
    })
}

pub fn legacy_byte(tag: &Tag) -> DataResult<'_, i8> {
    codec::number(tag).map(|number| number.int_value() as i8)
}

pub fn positive_int(tag: &Tag) -> DataResult<'_, i32> {
    codec::int(tag).flat_map(|value| {
        if value > 0 {
            DataResult::Success(value)
        } else {
            DataResult::error(move || format!("Value must be positive: {value}"))
        }
    })
}

pub fn custom_data(tag: &Tag) -> DataResult<'_, Compound> {
    let flattened = || {
        codec::string(tag).flat_map(|text| match CommandItems::new().snbt(&text) {
            Ok(Tag::Compound(parsed)) => DataResult::Success(parsed),
            Ok(parsed) => DataResult::error(move || format!("Expected compound tag, got {parsed}")),
            Err(message) => DataResult::error(move || message),
        })
    };
    either(compound_tag(tag), flattened).map(Either::unwrap)
}

pub fn compound_tag(tag: &Tag) -> DataResult<'_, Compound> {
    match tag {
        Tag::Compound(compound) => DataResult::Success(compound.clone()),
        other => DataResult::error(move || format!("Not a compound tag: {other}")),
    }
}

pub fn tag_list(tag: &Tag) -> DataResult<'_, Vec<String>> {
    let total = match tag {
        Tag::List(values) => values.len(),
        _ => 0,
    };
    codec::list(tag, codec::string).flat_map(move |mut tags| {
        if total <= MAX_TAGS {
            return DataResult::Success(tags);
        }
        tags.truncate(MAX_TAGS);
        DataResult::Error(Message::new(move || format!("List is too long: {total}, expected range [0-{MAX_TAGS}]")), Some(tags))
    })
}

pub fn identifier_of(tag: &Tag) -> DataResult<'_, String> {
    codec::string(tag).flat_map(|text| match identifier::read(&text) {
        Err(message) => DataResult::error(move || format!("Not a valid resource location: {text} {message}")),
        Ok(id) => DataResult::Success(id),
    })
}

pub fn entity_kind(tag: &Tag) -> DataResult<'_, usize> {
    identifier_of(tag).flat_map(|id| match entity_type_id(&id) {
        Some(kind) => DataResult::Success(kind),
        None => DataResult::error(move || format!("Unknown registry key in ResourceKey[minecraft:root / {ENTITY_TYPES}]: {id}")),
    })
}
