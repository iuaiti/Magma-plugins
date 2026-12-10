use calcite_codec::{DataResult, Fields, json};
use calcite_data::{GameRuleKind, game_rules};
use calcite_java::json::JsonElement;
use calcite_nbt::{Compound, Tag};

use crate::decode::{Decoding, decode};
use crate::encode::encode;
use crate::references::identifier;
use crate::schema::{
    Custom, Dispatch, Kinds, NON_NEGATIVE_INT, POSITIVE_INT, Preset, Schema, case, defaulted, fixed_reference, holder, inline, int_range, list, optional,
    required,
};
use crate::value::Value;

const GAME_RULE: &str = "minecraft:game_rule";
const ROOT: &str = "minecraft:root";

pub struct GameRules;

fn rule_value<'a>(decoding: &Decoding, name: &str, input: &'a JsonElement) -> DataResult<'a, Value> {
    let path = name.strip_prefix("minecraft:").unwrap_or(name);
    match game_rules().iter().find(|rule| rule.name == path).map(|rule| rule.kind) {
        Some(GameRuleKind::Int(rule)) => json::int(input).flat_map(move |value| DataResult::from_result(rule.check(value))).map(Value::Int),
        _ => decode(decoding, &Schema::Bool, input),
    }
}

impl Custom for GameRules {
    fn decode<'a>(&self, decoding: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        json::map(input).flat_map(|members| {
            let mut results = Fields::new();
            let mut entries = Vec::new();
            for (key, value) in members {
                let name = results.take(identifier(&JsonElement::String(key.clone())).detach().flat_map(|name| {
                    if calcite_data::registry(GAME_RULE).and_then(|rules| rules.id_of(&name)).is_some() {
                        DataResult::Success(name)
                    } else {
                        DataResult::error(move || format!("Unknown registry key in ResourceKey[{ROOT} / {GAME_RULE}]: {name}"))
                    }
                }));
                let Some(name) = name else {
                    continue;
                };
                if let Some(value) = results.take(rule_value(decoding, &name, value)) {
                    entries.push((Value::String(name), value));
                }
            }
            results.finish(|| Some(Value::Map(entries)))
        })
    }

    fn encode(&self, value: &Value) -> Tag {
        let Value::Map(entries) = value else {
            panic!("game rules decode to a map");
        };
        let mut compound = Compound::new();
        for (name, rule) in entries {
            compound.insert(name.text().to_owned(), encode(&Schema::Bool, rule));
        }
        Tag::Compound(compound)
    }
}

static ENVIRONMENT_HOLDER: Schema = holder("minecraft:test_environment", &TEST_ENVIRONMENT);
static ENVIRONMENTS: Schema = list(&ENVIRONMENT_HOLDER);
const CLOCK: Schema = fixed_reference("minecraft:world_clock");
const TIMELINE: Schema = fixed_reference("minecraft:timeline");
const TIMELINES: Schema = list(&TIMELINE);
const DIFFICULTIES: Schema = Schema::Enum(&["peaceful", "easy", "normal", "hard"]);
const WEATHERS: Schema = Schema::Enum(&["clear", "rain", "thunder"]);
const ROTATIONS: Schema = Schema::Enum(&["none", "clockwise_90", "180", "counterclockwise_90"]);
const PADDING: Schema = int_range(0, 128);

pub static TEST_ENVIRONMENT: Schema = Schema::Dispatch(Dispatch {
    key: "type",
    kinds: Kinds::Registry("minecraft:test_environment_definition_type"),
    cases: &[
        case("minecraft:all_of", &Schema::Record(&[required("definitions", &ENVIRONMENTS)])),
        case("minecraft:clock_time", &Schema::Record(&[required("clock", &CLOCK), required("time", &NON_NEGATIVE_INT)])),
        case("minecraft:difficulty", &Schema::Record(&[required("difficulty", &DIFFICULTIES)])),
        case("minecraft:function", &Schema::Record(&[optional("setup", &Schema::Identifier), optional("teardown", &Schema::Identifier)])),
        case("minecraft:game_rules", &Schema::Record(&[required("rules", &Schema::Custom(&GameRules))])),
        case("minecraft:timeline_attributes", &Schema::Record(&[required("timelines", &TIMELINES)])),
        case("minecraft:weather", &Schema::Record(&[required("weather", &WEATHERS)])),
    ],
});

static TEST_DATA: Schema = Schema::Record(&[
    required("environment", &ENVIRONMENT_HOLDER),
    defaulted("dimension", &Schema::Identifier, Preset::Str("minecraft:overworld")),
    required("structure", &Schema::Identifier),
    required("max_ticks", &POSITIVE_INT),
    defaulted("setup_ticks", &NON_NEGATIVE_INT, Preset::Int(0)),
    defaulted("required", &Schema::Bool, Preset::Bool(true)),
    defaulted("rotation", &ROTATIONS, Preset::Str("none")),
    defaulted("manual_only", &Schema::Bool, Preset::Bool(false)),
    defaulted("max_attempts", &POSITIVE_INT, Preset::Int(1)),
    defaulted("required_successes", &POSITIVE_INT, Preset::Int(1)),
    defaulted("sky_access", &Schema::Bool, Preset::Bool(false)),
    defaulted("padding", &PADDING, Preset::Int(0)),
]);

pub static TEST_INSTANCE: Schema = Schema::Dispatch(Dispatch {
    key: "type",
    kinds: Kinds::Registry("minecraft:test_instance_type"),
    cases: &[
        case("minecraft:block_based", &Schema::Record(&[inline(&TEST_DATA)])),
        case("minecraft:function", &Schema::Record(&[required("function", &Schema::Identifier), inline(&TEST_DATA)])),
    ],
});
