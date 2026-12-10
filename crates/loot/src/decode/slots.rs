use calcite_codec::json::{self, Members};
use calcite_codec::{DataResult, Either, Fields, either};
use calcite_java::json::JsonElement;

use crate::{SlotHolder, SlotSource};

use super::conditions::ENTITY_TARGETS;
use super::context_functions::container_kind;
use super::holders::{dispatch, identifier, owned, owned_slice, owned_str, tag_key, tag_references};
use super::predicates::{positive_int, tool_test};
use super::references::References;

const SLOT_SOURCE_TYPES: &str = "minecraft:slot_source_type";
pub const SLOT_SOURCES: &str = "minecraft:slot_source";

pub fn holder<'a>(input: &'a JsonElement, references: &References) -> DataResult<'a, SlotSource> {
    if let DataResult::Success(id) = identifier(input) {
        return reference(&id, references);
    }
    direct(input, references)
}

fn reference<'a>(id: &str, references: &References) -> DataResult<'a, SlotSource> {
    let owned = owned_str(id);
    references.refer(SLOT_SOURCES, id).map(|()| SlotSource::Reference(owned))
}

pub fn direct<'a>(input: &'a JsonElement, references: &References) -> DataResult<'a, SlotSource> {
    either(typed(input, references), || terms(input, references)).map(|found| match found {
        Either::Left(source) => source,
        Either::Right(terms) => SlotSource::Group(owned_slice(terms)),
    })
}

fn listed<'a>(input: &'a JsonElement, references: &References) -> DataResult<'a, SlotSource> {
    if let DataResult::Success(id) = identifier(input) {
        return reference(&id, references);
    }
    typed(input, references)
}

fn terms<'a>(input: &'a JsonElement, references: &References) -> DataResult<'a, Vec<SlotSource>> {
    let direct = || {
        either(json::list(input, |term| listed(term, references)), || listed(input, references)).map(|found| match found {
            Either::Left(list) => list,
            Either::Right(single) => vec![single],
        })
    };
    either(tag_key(input), direct).flat_map(|found| match found {
        Either::Left(_) => tag_references(SLOT_SOURCES, input, references, SlotSource::Reference),
        Either::Right(terms) => DataResult::Success(terms),
    })
}

pub fn typed<'a>(input: &'a JsonElement, references: &References) -> DataResult<'a, SlotSource> {
    dispatch(SLOT_SOURCE_TYPES, input, |kind, members| match kind {
        "minecraft:group" => json::field(members, "terms", |list| terms(list, references)).map(|terms| SlotSource::Group(owned_slice(terms))),
        "minecraft:filtered" => transformed(members, references, "item_filter", tool_test, |inner, filter| SlotSource::Filtered(inner, owned(filter))),
        "minecraft:limit_slots" => transformed(members, references, "limit", positive_int, SlotSource::Limit),
        "minecraft:contents" => transformed(members, references, "component", container_kind, SlotSource::Contents),
        "minecraft:slot_range" => range(members, references),
        _ => DataResult::Success(SlotSource::Empty),
    })
}

fn transformed<'a, T>(
    members: &'a Members,
    references: &References,
    name: &'static str,
    decode: impl FnOnce(&'a JsonElement) -> DataResult<'a, T>,
    build: impl FnOnce(Box<SlotSource>, T) -> SlotSource,
) -> DataResult<'a, SlotSource> {
    let mut fields = Fields::new();
    let inner = fields.take(json::field(members, "slot_source", |source| holder(source, references)));
    let value = fields.take(json::field(members, name, decode));
    fields.finish(|| Some(build(owned(inner?), value?)))
}

fn slot_holder(input: &JsonElement) -> DataResult<'_, SlotHolder> {
    json::string(input).flat_map(|name| {
        if let Some((_, target)) = ENTITY_TARGETS.iter().find(|(known, _)| *known == name) {
            return DataResult::Success(SlotHolder::Entity(*target));
        }
        match name {
            "block_entity" => DataResult::Success(SlotHolder::BlockEntity),
            "container" => DataResult::Success(SlotHolder::Container),
            other => {
                let other = other.to_owned();
                DataResult::error(move || format!("Unknown element id: {other}"))
            }
        }
    })
}

pub(super) fn named_range<'a>(name: &str) -> DataResult<'a, &'static [i32]> {
    match calcite_data::slot_ranges().iter().find(|range| range.name == name) {
        Some(range) => DataResult::Success(range.slots),
        None => {
            let name = name.to_owned();
            DataResult::error(move || format!("Unknown element name: {name}"))
        }
    }
}

fn slot_range(input: &JsonElement) -> DataResult<'_, &'static [i32]> {
    json::string(input).flat_map(named_range)
}

fn range<'a>(members: &'a Members, references: &References) -> DataResult<'a, SlotSource> {
    references.reads_slots();
    let mut fields = Fields::new();
    let holder = fields.take(json::optional_field(members, "source", slot_holder));
    let slots = fields.take(json::field(members, "slots", slot_range));
    fields.finish(|| Some(SlotSource::Range { holder: holder?.unwrap_or(SlotHolder::Container), slots: slots? }))
}
