use std::fmt;
use std::sync::Arc;

use calcite_brigadier::{StringReader, Suggestions};
use calcite_data::slot_ranges;
use calcite_loot::decode::LootDecoder;
use calcite_loot::validate::{Problem, Root, element};
use calcite_loot::{Loot, SlotHolder, SlotSource};

use super::super::message::{CommandError, Message, failure_at, string as string_tag};
use super::super::suggestions::{Builder, matching};
use super::resource_or_id::{ResourceOrId, parse_decoded};

const REGISTRY: &str = "minecraft:slot_source";
pub const SLOT_SOURCE_CONTEXT: &str = "minecraft:command_slot_source";

#[derive(Clone)]
pub enum SlotArgument {
    Range(usize),
    Named(String, Loot<SlotSource>),
    Inline(Arc<SlotSource>),
}

impl fmt::Debug for SlotArgument {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SlotArgument::Range(index) => write!(formatter, "Range({index})"),
            SlotArgument::Named(id, _) => write!(formatter, "Named({id})"),
            SlotArgument::Inline(_) => write!(formatter, "Inline"),
        }
    }
}

impl PartialEq for SlotArgument {
    fn eq(&self, other: &SlotArgument) -> bool {
        match (self, other) {
            (SlotArgument::Range(left), SlotArgument::Range(right)) => left == right,
            (SlotArgument::Named(left, _), SlotArgument::Named(right, _)) => left == right,
            (SlotArgument::Inline(left), SlotArgument::Inline(right)) => Arc::ptr_eq(left, right),
            _ => false,
        }
    }
}

impl SlotArgument {
    pub fn name(&self) -> Option<&str> {
        match self {
            SlotArgument::Range(index) => Some(slot_ranges()[*index].name),
            SlotArgument::Named(id, _) => Some(id),
            SlotArgument::Inline(_) => None,
        }
    }

    pub fn problems(&self) -> Vec<Problem> {
        let named = match self {
            SlotArgument::Named(id, _) => Some((REGISTRY, id.as_str())),
            SlotArgument::Range(_) | SlotArgument::Inline(_) => None,
        };
        self.with_source(|source| element(SLOT_SOURCE_CONTEXT, named, Root::SlotSource(source)))
    }

    pub fn with_source<T>(&self, read: impl FnOnce(&SlotSource) -> T) -> T {
        match self {
            SlotArgument::Range(index) => read(&SlotSource::Range { holder: SlotHolder::Container, slots: slot_ranges()[*index].slots }),
            SlotArgument::Named(_, found) => read(found),
            SlotArgument::Inline(inline) => read(inline),
        }
    }
}

pub fn parse_slot_source(reader: &mut StringReader) -> Result<SlotArgument, CommandError> {
    let start = reader.cursor();
    while reader.peek().is_some_and(|c| c != ' ') {
        reader.skip();
    }
    let name = &reader.string()[start..reader.cursor()];
    if let Some(index) = slot_ranges().iter().position(|range| range.name == name) {
        return Ok(SlotArgument::Range(index));
    }
    reader.set_cursor(start);
    let decoder = LootDecoder::inline(crate::game::check_loot_path);
    let found = parse_decoded(reader, REGISTRY, calcite_loot::slot_source, |tag| decoder.inline_slot_source(tag))?;
    decoder.note_inline_reads();
    Ok(match found {
        ResourceOrId::Id(id, found) => SlotArgument::Named(id, found),
        ResourceOrId::Inline(inline) => SlotArgument::Inline(Arc::new(inline)),
    })
}

pub fn parse_item_slot(reader: &mut StringReader) -> Result<i32, CommandError> {
    let start = reader.cursor();
    while reader.peek().is_some_and(|c| c != ' ') {
        reader.skip();
    }
    let name = &reader.string()[start..reader.cursor()];
    let Some(range) = slot_ranges().iter().find(|range| range.name == name) else {
        return Err(failure_at("slot.unknown", vec![string_tag(name)], reader));
    };
    match range.slots {
        [slot] => Ok(*slot),
        _ => Err(failure_at("slot.only_single_allowed", vec![string_tag(name)], reader)),
    }
}

pub fn suggest_item_slot(builder: Builder) -> Suggestions<Message> {
    let single = slot_ranges().iter().filter(|range| range.slots.len() == 1);
    matching(single.map(|range| range.name), builder)
}

pub fn suggest_slot_source(builder: Builder) -> Suggestions<Message> {
    matching(slot_ranges().iter().map(|range| range.name), builder)
}
