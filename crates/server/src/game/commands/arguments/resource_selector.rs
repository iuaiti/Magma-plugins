use calcite_brigadier::StringReader;

use super::super::super::gametest::parse_selection;
use super::super::message::{CommandError, failure, string as string_tag};

pub const TEST_INSTANCES: &str = "minecraft:test_instance";

pub fn parse_resource_selector(reader: &mut StringReader) -> String {
    parse_selection(reader).0
}

pub fn select_resources(pattern: &str) -> Result<Vec<String>, CommandError> {
    let (_, tests) = parse_selection(&mut StringReader::new(pattern));
    let found: Vec<String> = tests.into_iter().map(|test| test.id).collect();
    if found.is_empty() {
        return Err(failure("argument.resource_selector.not_found", vec![string_tag(pattern), string_tag(TEST_INSTANCES)]));
    }
    Ok(found)
}
