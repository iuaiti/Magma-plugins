use calcite_codec::DataResult;
use calcite_java::json::JsonElement;
use calcite_nbt::Tag;

use super::block_predicates::BLOCK_PREDICATE;
use super::block_states::{BLOCK_STATE, FULL_STATE};
use super::int_providers::INT_PROVIDER;
use super::noise::NOISE_PARAMETERS;
use super::positions::{DIRECTION, decode_xor};
use super::ranges::InclusiveRange;
use crate::decode::{Decoding, decode};
use crate::encode::encode;
use crate::schema::{Custom, Dispatch, Field, Kinds, NON_NEGATIVE_INT, POSITIVE_FLOAT, Schema, case, codec_float_range, holder, list, non_empty_list, optional, required};
use crate::value::Value;

pub const COPY_PROPERTIES: u16 = 0;
pub const DUAL_NOISE: u16 = 1;
pub const NOISE: u16 = 2;
pub const NOISE_THRESHOLD: u16 = 3;
pub const RANDOM_BLOCK: u16 = 4;
pub const RANDOMIZED_INT: u16 = 5;
pub const ROTATED: u16 = 6;
pub const RULE_BASED: u16 = 7;
pub const SIMPLE: u16 = 8;
pub const WEIGHTED: u16 = 9;

const STATES: Schema = non_empty_list(&BLOCK_STATE);
const SEED: Field = required("seed", &Schema::Long);
const NOISE_FIELD: Field = required("noise", &NOISE_PARAMETERS);
const SCALE: Field = required("scale", &POSITIVE_FLOAT);
const VARIETY: Schema = Schema::Custom(&InclusiveRange { min: 1, max: 64 });
static RULE: Schema = Schema::Record(&[required("if_true", &BLOCK_PREDICATE), required("then", &BLOCK_STATE_PROVIDER)]);
static RULES: Schema = list(&RULE);
const WEIGHTED_STATE: Schema = Schema::Record(&[required("data", &BLOCK_STATE), required("weight", &NON_NEGATIVE_INT)]);
const WEIGHTED_STATES: Schema = Schema::Custom(&WeightedStates);
const THRESHOLD: Schema = codec_float_range(-1.0, 1.0);
const HIGH_CHANCE: Schema = codec_float_range(0.0, 1.0);

static TYPED: Schema = Schema::Dispatch(Dispatch {
    key: "type",
    kinds: Kinds::Registry("minecraft:worldgen/block_state_provider_type"),
    cases: &[
        case("minecraft:copy_properties", &Schema::Record(&[required("source", &BLOCK_STATE_PROVIDER)])),
        case(
            "minecraft:dual_noise",
            &Schema::Record(&[required("variety", &VARIETY), required("slow_noise", &NOISE_PARAMETERS), required("slow_scale", &POSITIVE_FLOAT), SEED, NOISE_FIELD, SCALE, required("states", &STATES)]),
        ),
        case("minecraft:noise", &Schema::Record(&[SEED, NOISE_FIELD, SCALE, required("states", &STATES)])),
        case(
            "minecraft:noise_threshold",
            &Schema::Record(&[
                SEED,
                NOISE_FIELD,
                SCALE,
                required("threshold", &THRESHOLD),
                required("high_chance", &HIGH_CHANCE),
                required("default_state", &BLOCK_STATE),
                required("low_states", &STATES),
                required("high_states", &STATES),
            ]),
        ),
        case("minecraft:random_block", &Schema::Record(&[required("blocks", &Schema::HolderSet("minecraft:block"))])),
        case("minecraft:randomized_int", &Schema::Record(&[required("source", &BLOCK_STATE_PROVIDER), required("property", &Schema::String), required("values", &INT_PROVIDER)])),
        case("minecraft:rotated", &Schema::Record(&[required("state", &BLOCK_STATE_PROVIDER), optional("direction", &DIRECTION)])),
        case("minecraft:rule_based", &Schema::Record(&[optional("fallback", &BLOCK_STATE_PROVIDER), required("rules", &RULES)])),
        case("minecraft:simple", &Schema::Record(&[required("state", &BLOCK_STATE)])),
        case("minecraft:weighted", &Schema::Record(&[required("entries", &WEIGHTED_STATES)])),
    ],
});

pub struct StateProvider;

pub const STATE_PROVIDER: Schema = Schema::Custom(&StateProvider);
pub static BLOCK_STATE_PROVIDER: Schema = holder("minecraft:worldgen/block_state_provider", &STATE_PROVIDER);

impl Custom for StateProvider {
    fn decode<'a>(&self, decoding: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        decode_xor(decoding, &FULL_STATE, &TYPED, input).map(|value| match value {
            Value::Second(typed) => match *typed {
                Value::Case(SIMPLE, body) => Value::First(Box::new(body.at(0).clone())),
                other => Value::Second(Box::new(other)),
            },
            first => first,
        })
    }

    fn encode(&self, value: &Value) -> Tag {
        match value {
            Value::First(state) => encode(&FULL_STATE, state),
            Value::Second(typed) => encode(&TYPED, typed),
            other => panic!("a state provider is a state or a typed provider, not {other:?}"),
        }
    }
}

pub struct WeightedStates;

impl Custom for WeightedStates {
    fn decode<'a>(&self, decoding: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        calcite_codec::json::list(input, |entry| decode(decoding, &WEIGHTED_STATE, entry)).flat_map(|entries| {
            if entries.iter().all(|entry| entry.at(1).int() == 0) {
                return DataResult::fixed("Weighted list must contain at least one entry with non-zero weight");
            }
            DataResult::Success(Value::List(entries))
        })
    }

    fn encode(&self, value: &Value) -> Tag {
        Tag::List(value.items().iter().map(|entry| encode(&WEIGHTED_STATE, entry)).collect())
    }
}
