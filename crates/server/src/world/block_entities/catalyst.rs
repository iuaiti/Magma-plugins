use calcite_codec::{self as codec, DataResult, Fields};
use calcite_data::Direction;
use calcite_nbt::{Compound, Tag};
use calcite_worldgen::feature::{SculkCursor, SculkSpreader};

use crate::game::entities::load_codecs::block_pos;

const CURSORS: &str = "cursors";
const POS: &str = "pos";
const CHARGE: &str = "charge";
const DECAY_DELAY: &str = "decay_delay";
const UPDATE_DELAY: &str = "update_delay";
const FACINGS: &str = "facings";
const MAX_LOADED: usize = 32;
const MAX_CHARGE: i32 = 1000;
const MAX_DECAY_DELAY: i32 = 1;
const DEFAULT_DECAY_DELAY: i32 = 1;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SculkCatalyst {
    pub spreader: SculkSpreader,
}

impl SculkCatalyst {
    pub fn load(tag: &Compound) -> SculkCatalyst {
        let mut spreader = SculkSpreader::default();
        for cursor in tag.get(CURSORS).map(load_cursors).unwrap_or_default() {
            spreader.add_cursor(cursor);
        }
        SculkCatalyst { spreader }
    }

    pub fn save(&self, tag: &mut Compound) {
        tag.insert(CURSORS.to_owned(), Tag::List(self.spreader.cursors.iter().map(save_cursor).collect()));
    }
}

fn load_cursors(tag: &Tag) -> Vec<SculkCursor> {
    let Tag::List(elements) = tag else {
        return Vec::new();
    };
    let mut cursors = Vec::new();
    for element in elements {
        if cursors.len() >= MAX_LOADED {
            break;
        }
        cursors.extend(load_cursor(element).result_or_partial());
    }
    cursors
}

fn load_cursor(tag: &Tag) -> DataResult<'_, SculkCursor> {
    codec::map(tag).flat_map(|map| {
        let mut fields = Fields::new();
        let position = fields.take(codec::field(map, POS, block_pos));
        let charge = fields.take(codec::optional_field(map, CHARGE, |value| int_range(value, MAX_CHARGE)));
        let decay_delay = fields.take(codec::optional_field(map, DECAY_DELAY, |value| int_range(value, MAX_DECAY_DELAY)));
        let update_delay = fields.take(codec::optional_field(map, UPDATE_DELAY, |value| int_range(value, i32::MAX)));
        let facings = fields.take(codec::lenient_optional_field(map, FACINGS, load_facings));
        fields.finish(|| {
            Some(SculkCursor {
                position: position?,
                charge: charge?.unwrap_or(0),
                decay_delay: decay_delay?.unwrap_or(DEFAULT_DECAY_DELAY),
                update_delay: update_delay?.unwrap_or(0),
                facings: facings?,
            })
        })
    })
}

fn int_range(tag: &Tag, max: i32) -> DataResult<'_, i32> {
    codec::int(tag).flat_map(|value| {
        if (0..=max).contains(&value) {
            DataResult::Success(value)
        } else {
            DataResult::error(move || format!("Value {value} outside of range [0:{max}]"))
        }
    })
}

fn load_facings(tag: &Tag) -> DataResult<'_, u8> {
    codec::list(tag, |name| {
        codec::string(name).flat_map(|name| match Direction::ALL.iter().position(|direction| direction.name() == name) {
            Some(index) => DataResult::Success(index),
            None => DataResult::error(move || format!("Unknown element name: {name}")),
        })
    })
    .map(|indices| indices.into_iter().fold(0u8, |faces, index| faces | 1 << index))
}

fn save_cursor(cursor: &SculkCursor) -> Tag {
    let mut tag = Compound::new();
    tag.insert(POS.to_owned(), Tag::IntArray(cursor.position.to_vec()));
    if cursor.charge != 0 {
        tag.insert(CHARGE.to_owned(), Tag::Int(cursor.charge));
    }
    if cursor.decay_delay != DEFAULT_DECAY_DELAY {
        tag.insert(DECAY_DELAY.to_owned(), Tag::Int(cursor.decay_delay));
    }
    if cursor.update_delay != 0 {
        tag.insert(UPDATE_DELAY.to_owned(), Tag::Int(cursor.update_delay));
    }
    if let Some(faces) = cursor.facings {
        let names = Direction::ALL
            .iter()
            .enumerate()
            .filter(|(index, _)| faces & 1 << index != 0)
            .map(|(_, direction)| Tag::String(direction.name().to_owned()))
            .collect();
        tag.insert(FACINGS.to_owned(), Tag::List(names));
    }
    Tag::Compound(tag)
}
