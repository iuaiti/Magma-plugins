use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::Deserialize;
use calcite_codec::json::{self, Members};

const CONTEXT: &str = include_str!("../data/context.toml");

#[derive(Deserialize)]
struct ContextSets {
    default: String,
    sets: BTreeMap<String, Vec<String>>,
}

struct ParamSet {
    allowed: Vec<String>,
    label: String,
}

struct Sets {
    default: String,
    sets: BTreeMap<String, ParamSet>,
}

const REQUIRED: char = '!';

static SETS: LazyLock<Sets> = LazyLock::new(|| {
    let read: ContextSets = toml::from_str(CONTEXT).unwrap_or_else(|error| panic!("crates/loot/data/context.toml is broken: {error}"));
    assert!(read.sets.contains_key(&read.default), "crates/loot/data/context.toml names a default set it lacks");
    let sets = read
        .sets
        .into_iter()
        .map(|(name, params)| {
            let allowed = params.iter().map(|param| param.trim_start_matches(REQUIRED).to_owned()).collect();
            let label = params.iter().map(|param| match param.strip_prefix(REQUIRED) {
                Some(required) => format!("{REQUIRED}minecraft:{required}"),
                None => format!("minecraft:{param}"),
            });
            (name, ParamSet { allowed, label: format!("[{}]", label.collect::<Vec<_>>().join(", ")) })
        })
        .collect();
    Sets { default: read.default, sets }
});

pub fn default_set() -> &'static str {
    &SETS.default
}

pub fn known(set: &str) -> bool {
    SETS.sets.contains_key(set)
}

pub fn allowed(set: &str) -> &'static [String] {
    SETS.sets.get(set).map_or(&[], |found| found.allowed.as_slice())
}

pub fn label(set: &str) -> &'static str {
    SETS.sets.get(set).map_or("[]", |found| found.label.as_str())
}

pub fn table_params(members: &Members) -> Box<str> {
    let named = json::get(members, "type")
        .and_then(|kind| kind.as_str())
        .and_then(|kind| calcite_data::identifier::read(kind).ok())
        .filter(|kind| SETS.sets.contains_key(kind));
    named.as_deref().unwrap_or(&SETS.default).into()
}
