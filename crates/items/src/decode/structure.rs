use calcite_codec::{self as codec, DataResult, Either, Fields, Message, either, json_nbt};
use calcite_nbt::{Compound, Tag};

use super::{Context, decode, identifier, lookup_built_in};
use crate::schema::{Bounds, Case, DispatchKey, Field, ListShape, Presence, Schema};
use crate::value::Value;

struct Collected<'a> {
    values: Vec<Value>,
    messages: Vec<Message<'a>>,
    total: usize,
}

impl<'a> Collected<'a> {
    fn accept(&mut self, max: usize, element: impl FnOnce() -> DataResult<'a, Value>) {
        self.total += 1;
        if self.values.len() >= max {
            return;
        }
        match element() {
            DataResult::Success(value) => self.values.push(value),
            DataResult::Error(message, partial) => {
                self.messages.push(message);
                self.values.extend(partial);
            }
        }
    }
}

fn bound(size: usize) -> String {
    if size == usize::MAX {
        i32::MAX.to_string()
    } else {
        size.to_string()
    }
}

pub fn list<'a>(context: &dyn Context, shape: &ListShape, tag: &'a Tag) -> DataResult<'a, Value> {
    let mut collected = Collected {
        values: Vec::new(),
        messages: Vec::new(),
        total: 0,
    };
    let element = shape.element;
    match tag {
        Tag::List(items) => {
            for item in items {
                collected.accept(shape.max, || decode(context, element, item));
            }
        }
        Tag::ByteArray(values) => {
            for value in values {
                collected.accept(shape.max, || decode(context, element, &Tag::Byte(*value)).detach());
            }
        }
        Tag::IntArray(values) => {
            for value in values {
                collected.accept(shape.max, || decode(context, element, &Tag::Int(*value)).detach());
            }
        }
        Tag::LongArray(values) => {
            for value in values {
                collected.accept(shape.max, || decode(context, element, &Tag::Long(*value)).detach());
            }
        }
        other => return codec::not_a_list(other),
    }
    let Collected {
        mut values,
        messages,
        total,
    } = collected;
    let (min, max) = (bound(shape.min), bound(shape.max));
    if values.len() < shape.min {
        let size = values.len();
        return DataResult::error(move || format!("List is too short: {size}, expected range [{min}-{max}]"));
    }
    if shape.distinct {
        let mut unique: Vec<Value> = Vec::with_capacity(values.len());
        for value in values {
            if !unique.contains(&value) {
                unique.push(value);
            }
        }
        values = unique;
    }
    let decoded = if total > shape.max {
        DataResult::Error(
            Message::new(move || format!("List is too long: {total}, expected range [{min}-{max}]")),
            Some(values),
        )
    } else {
        match messages.into_iter().rev().reduce(Message::append) {
            None => DataResult::Success(values),
            Some(message) => DataResult::Error(message, Some(values)),
        }
    };
    bounded(decoded, shape.bounds).map(Value::List)
}

fn bounded(decoded: DataResult<'_, Vec<Value>>, bounds: Bounds) -> DataResult<'_, Vec<Value>> {
    match bounds {
        Bounds::Range => decoded,
        Bounds::NonEmpty => decoded.flat_map(|values| {
            if values.is_empty() {
                DataResult::fixed("List must have contents")
            } else {
                DataResult::Success(values)
            }
        }),
        Bounds::Exact(size) => decoded.flat_map(move |mut values| {
            if values.len() == size {
                return DataResult::Success(values);
            }
            let message = Message::new(move || format!("Input is not a list of {size} elements"));
            if values.len() >= size {
                values.truncate(size);
                DataResult::Error(message, Some(values))
            } else {
                DataResult::Error(message, None)
            }
        }),
    }
}

pub fn compact_list<'a>(context: &dyn Context, shape: &ListShape, tag: &'a Tag) -> DataResult<'a, Value> {
    either(list(context, shape, tag), || {
        decode(context, shape.element, tag).map(|value| Value::List(vec![value]))
    })
    .map(Either::unwrap)
}

pub fn pair<'a>(key: DataResult<'a, Value>, value: DataResult<'a, Value>) -> DataResult<'a, (Value, Value)> {
    match (key, value) {
        (DataResult::Success(key), DataResult::Success(value)) => DataResult::Success((key, value)),
        (DataResult::Success(key), DataResult::Error(message, value)) => {
            DataResult::Error(message, value.map(|value| (key, value)))
        }
        (DataResult::Error(message, key), DataResult::Success(value)) => {
            DataResult::Error(message, key.map(|key| (key, value)))
        }
        (DataResult::Error(first, key), DataResult::Error(second, value)) => {
            DataResult::Error(second.append(first), key.zip(value))
        }
    }
}

pub fn map_entries<'a>(
    compound: &'a Compound,
    mut entry: impl FnMut(&'a str, &'a Tag) -> DataResult<'a, (Value, Value)>,
    describe: fn(&Value) -> String,
) -> DataResult<'a, Vec<(Value, Value)>> {
    let mut entries: Vec<(Value, Value)> = Vec::new();
    let mut messages: Vec<Message<'a>> = Vec::new();
    let mut failed: Vec<(&str, &Tag)> = Vec::new();
    for (key, value) in json_nbt::entries(compound) {
        let (message, decoded) = match entry(key, value) {
            DataResult::Success(decoded) => (None, Some(decoded)),
            DataResult::Error(message, decoded) => (Some(message), decoded),
        };
        if let Some((decoded_key, decoded_value)) = decoded {
            if entries.iter().any(|(existing, _)| *existing == decoded_key) {
                failed.push((key, value));
                let name = describe(&decoded_key);
                messages.push(Message::new(move || format!("Duplicate entry for key: '{name}'")));
                continue;
            }
            entries.push((decoded_key, decoded_value));
        }
        if let Some(message) = message {
            failed.push((key, value));
            messages.push(message);
        }
    }
    match messages.into_iter().rev().reduce(Message::append) {
        None => DataResult::Success(entries),
        Some(message) => {
            let failed = json_nbt::missed(&failed);
            DataResult::Error(
                Message::new(move || format!("{} missed input: {failed}", message.render())),
                Some(entries),
            )
        }
    }
}

fn describe_key(key: &Value) -> String {
    match key {
        Value::String(text) | Value::Named(text) => text.clone(),
        other => format!("{other:?}"),
    }
}

pub fn map<'a>(context: &dyn Context, key: &Schema, value: &Schema, tag: &'a Tag) -> DataResult<'a, Value> {
    codec::map(tag).flat_map(|compound| {
        map_entries(
            compound,
            |name, entry| {
                let decoded_key = decode(context, key, &Tag::String(name.to_owned())).detach();
                pair(decoded_key, decode(context, value, entry))
            },
            describe_key,
        )
        .map(Value::Map)
    })
}

pub fn or_partial(result: DataResult<'_, Value>, fallback: Value) -> DataResult<'_, Value> {
    match result {
        DataResult::Error(message, None) => DataResult::Error(message, Some(fallback)),
        other => other,
    }
}

pub fn record<'a>(context: &dyn Context, fields: &[Field], tag: &'a Tag) -> DataResult<'a, Value> {
    codec::map(tag).flat_map(|map| record_fields(context, fields, tag, map))
}

fn fallback(values: &[Option<Value>], index: usize) -> Value {
    values[index].clone().unwrap_or(Value::Absent)
}

fn record_fields<'a>(context: &dyn Context, fields: &[Field], tag: &'a Tag, map: &'a Compound) -> DataResult<'a, Value> {
    let mut collected = Fields::new();
    let mut values: Vec<Option<Value>> = Vec::with_capacity(fields.len());
    for field in fields {
        let value = match (&field.presence, map.get(field.name)) {
            (Presence::Inline, _) => collected.take(inline(context, field.schema, tag)),
            (Presence::Required, _) => collected.take(codec::field(map, field.name, |present| {
                decode(context, field.schema, present)
            })),
            (Presence::Optional | Presence::Lenient, None) => Some(Value::Absent),
            (
                Presence::Default(preset) | Presence::Always(preset) | Presence::LenientDefault(preset),
                None,
            ) => Some(preset.value()),
            (Presence::Fallback(index), None) => Some(fallback(&values, *index)),
            (Presence::Optional, Some(present)) => {
                collected.take(or_partial(decode(context, field.schema, present), Value::Absent))
            }
            (Presence::Lenient, Some(present)) => match decode(context, field.schema, present) {
                DataResult::Success(value) => Some(value),
                DataResult::Error(..) => Some(Value::Absent),
            },
            (Presence::LenientDefault(preset), Some(present)) => match decode(context, field.schema, present) {
                DataResult::Success(value) => Some(value),
                DataResult::Error(..) => Some(preset.value()),
            },
            (Presence::Default(preset) | Presence::Always(preset), Some(present)) => {
                collected.take(or_partial(decode(context, field.schema, present), preset.value()))
            }
            (Presence::Fallback(index), Some(present)) => {
                let fallback = fallback(&values, *index);
                collected.take(or_partial(decode(context, field.schema, present), fallback))
            }
        };
        values.push(value);
    }
    collected.finish(|| values.into_iter().collect::<Option<Vec<Value>>>().map(Value::Record))
}

fn inline<'a>(context: &dyn Context, schema: &Schema, tag: &'a Tag) -> DataResult<'a, Value> {
    let Schema::Either {
        first,
        second,
        tagged,
    } = schema
    else {
        return decode(context, schema, tag);
    };
    let side = |index: u16, value: Value| {
        if *tagged {
            Value::Choice(index, Box::new(value))
        } else {
            value
        }
    };
    let (first_message, first_partial) = match decode(context, first, tag) {
        DataResult::Success(value) => return DataResult::Success(side(0, value)),
        DataResult::Error(message, partial) => (message, partial),
    };
    match decode(context, second, tag) {
        DataResult::Success(value) => DataResult::Success(side(1, value)),
        DataResult::Error(message, partial) => DataResult::Error(
            message.append(first_message),
            first_partial.and(partial).map(|value| side(1, value)),
        ),
    }
}

pub fn alternatives<'a>(context: &dyn Context, first: &Schema, second: &Schema, tagged: bool, tag: &'a Tag) -> DataResult<'a, Value> {
    either(decode(context, first, tag), || decode(context, second, tag)).map(|side| match (side, tagged) {
        (Either::Left(value), true) => Value::Choice(0, Box::new(value)),
        (Either::Right(value), true) => Value::Choice(1, Box::new(value)),
        (side, false) => side.unwrap(),
    })
}

pub fn dispatch<'a>(
    context: &dyn Context,
    key: &'static str,
    by: DispatchKey,
    cases: &'static [Case],
    tag: &'a Tag,
) -> DataResult<'a, Value> {
    codec::map(tag).flat_map(|map| {
        codec::field(map, key, |name| case_index(by, cases, name)).flat_map(|index| {
            decode(context, cases[index].body, tag).map(move |value| Value::Choice(index as u16, Box::new(value)))
        })
    })
}

fn case_index<'a>(by: DispatchKey, cases: &'static [Case], tag: &'a Tag) -> DataResult<'a, usize> {
    let position = move |name: &str| cases.iter().position(|case| case.name == name);
    match by {
        DispatchKey::Registry(registry) => identifier(tag).flat_map(move |name| match position(&name) {
            Some(index) => DataResult::Success(index),
            None => lookup_built_in(registry, name).flat_map(|_| DataResult::fixed("Unported dispatch case")),
        }),
        DispatchKey::Name => codec::string(tag).flat_map(move |name| match position(&name) {
            Some(index) => DataResult::Success(index),
            None => DataResult::error(move || format!("Unknown element name: {name}")),
        }),
    }
}
