use calcite_codec::{self as codec, DataResult, Fields};
use calcite_data::identifier;
use calcite_nbt::{Compound, Tag};

use crate::game::component::{self, Decoding};
use crate::game::entities::load_codecs::block_pos;

const DATA: &str = "data";
const ERRORS: &str = "errors";
const TEST: &str = "test";
const SIZE: &str = "size";
const ROTATION: &str = "rotation";
const IGNORE_ENTITIES: &str = "ignore_entities";
const STATUS: &str = "status";
const ERROR_MESSAGE: &str = "error_message";
const POS: &str = "pos";
const TEXT: &str = "text";
const ROTATIONS: [&str; 4] = ["none", "clockwise_90", "180", "counterclockwise_90"];
const STATUSES: [&str; 3] = ["cleared", "running", "finished"];

#[derive(Clone, Debug, PartialEq)]
pub struct TestData {
    pub test: Option<String>,
    pub size: [i32; 3],
    pub rotation: &'static str,
    pub ignore_entities: bool,
    pub status: &'static str,
    pub error_message: Option<Tag>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TestInstance {
    pub data: TestData,
    pub errors: Vec<Tag>,
}

impl Default for TestInstance {
    fn default() -> TestInstance {
        let data = TestData { test: None, size: [0; 3], rotation: ROTATIONS[0], ignore_entities: false, status: STATUSES[0], error_message: None };
        TestInstance { data, errors: Vec::new() }
    }
}

fn named<'a>(tag: &'a Tag, names: &[&'static str]) -> DataResult<'a, &'static str> {
    codec::string(tag).flat_map(|name| match names.iter().copied().find(|known| *known == name) {
        Some(known) => DataResult::Success(known),
        None => DataResult::error(move || format!("Unknown element name: {name}")),
    })
}

fn test_key(tag: &Tag) -> DataResult<'_, String> {
    codec::string(tag).flat_map(|name| match identifier::read(&name) {
        Ok(key) => DataResult::Success(key),
        Err(message) => DataResult::error(move || message),
    })
}

fn text(tag: &Tag) -> DataResult<'_, Tag> {
    component::decode(&Decoding::new(), tag).map(|text| component::encode(&text))
}

fn test_data(tag: &Tag) -> DataResult<'_, TestData> {
    codec::map(tag).flat_map(|data| {
        let mut fields = Fields::new();
        let test = fields.take(codec::optional_field(data, TEST, test_key));
        let size = fields.take(codec::field(data, SIZE, block_pos));
        let rotation = fields.take(codec::field(data, ROTATION, |rotation| named(rotation, &ROTATIONS)));
        let ignore_entities = fields.take(codec::field(data, IGNORE_ENTITIES, codec::boolean));
        let status = fields.take(codec::field(data, STATUS, |status| named(status, &STATUSES)));
        let error_message = fields.take(codec::optional_field(data, ERROR_MESSAGE, text));
        fields.finish(|| {
            Some(TestData {
                test: test?,
                size: size?,
                rotation: rotation?,
                ignore_entities: ignore_entities?,
                status: status?,
                error_message: error_message?,
            })
        })
    })
}

fn error_marker(tag: &Tag) -> DataResult<'_, Tag> {
    codec::map(tag).flat_map(|marker| {
        let mut fields = Fields::new();
        let pos = fields.take(codec::field(marker, POS, block_pos));
        let text = fields.take(codec::field(marker, TEXT, text));
        fields.finish(|| {
            let mut saved = Compound::new();
            saved.insert(POS.to_owned(), Tag::IntArray(pos?.to_vec()));
            saved.insert(TEXT.to_owned(), text?);
            Some(Tag::Compound(saved))
        })
    })
}

impl TestInstance {
    pub fn load(&mut self, tag: &Compound) {
        if let Some(data) = tag.get(DATA).and_then(|data| test_data(data).result_or_partial()) {
            self.data = data;
        }
        self.errors = tag.get(ERRORS).and_then(|errors| codec::list(errors, error_marker).result_or_partial()).unwrap_or_default();
    }

    pub fn save(&self, tag: &mut Compound) {
        let data = &self.data;
        let mut saved = Compound::new();
        if let Some(test) = &data.test {
            saved.insert(TEST.to_owned(), Tag::String(test.clone()));
        }
        saved.insert(SIZE.to_owned(), Tag::IntArray(data.size.to_vec()));
        saved.insert(ROTATION.to_owned(), Tag::String(data.rotation.to_owned()));
        saved.insert(IGNORE_ENTITIES.to_owned(), Tag::Byte(i8::from(data.ignore_entities)));
        saved.insert(STATUS.to_owned(), Tag::String(data.status.to_owned()));
        if let Some(message) = &data.error_message {
            saved.insert(ERROR_MESSAGE.to_owned(), message.clone());
        }
        tag.insert(DATA.to_owned(), Tag::Compound(saved));
        if !self.errors.is_empty() {
            tag.insert(ERRORS.to_owned(), Tag::List(self.errors.clone()));
        }
    }
}
