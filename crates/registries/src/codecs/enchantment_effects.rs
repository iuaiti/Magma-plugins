use calcite_codec::json::{self, Members};
use calcite_codec::DataResult;
use calcite_java::json::JsonElement;
use calcite_nbt::Tag;

use super::block_predicates::BLOCK_PREDICATE;
use super::common::SOUND_EVENT;
use super::float_providers::{FLOAT_PROVIDER, FloatProvider};
use super::level_values::LEVEL_BASED_VALUE;
use super::particles::PARTICLE;
use super::positions::{VEC3I, ZERO};
use super::state_providers::BLOCK_STATE_PROVIDER;
use crate::decode::{Decoding, decode, record};
use crate::encode::encode;
use crate::schema::{
    Custom, DOUBLE, Dispatch, FLOAT, Field, Kinds, ListShape, NON_NEGATIVE_INT, POSITIVE_FLOAT, Preset, Schema, by_name, case, defaulted, inline, list, optional,
    reference, required,
};
use crate::value::Value;

pub struct Vec3;

pub static VEC3: Schema = Schema::Custom(&Vec3);
static DOUBLES: Schema = list(&DOUBLE);

impl Custom for Vec3 {
    fn decode<'a>(&self, decoding: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        decode(decoding, &DOUBLES, input).flat_map(|value| match value.items().len() {
            3 => DataResult::Success(value),
            size if size > 3 => DataResult::Error(calcite_codec::Message::new(|| "Input is not a list of 3 elements".to_owned()), Some(Value::List(value.items()[..3].to_vec()))),
            _ => DataResult::fixed("Input is not a list of 3 elements"),
        })
    }

    fn encode(&self, value: &Value) -> Tag {
        encode(&DOUBLES, value)
    }
}

const VEC3_ZERO: Preset = Preset::Built(|| Value::List(vec![Value::Double(0.0); 3]));
static EMPTY_SOUND_LIST: Schema = Schema::List(ListShape { element: &SOUND_EVENT, min: 0, max: 255 });
static SOUNDS: Schema = Schema::Custom(&CompactSounds);
static VOLUME: Schema = Schema::Custom(&FloatProvider::within(1.0E-5, 10.0));
static PITCH: Schema = Schema::Custom(&FloatProvider::within(1.0E-5, 2.0));
static GAME_EVENT: Schema = reference("minecraft:game_event");
static EXPLOSION_INTERACTION: Schema = Schema::Enum(&["none", "block", "mob", "tnt", "trigger"]);
static PARTICLE_INFO: Schema = Schema::Record(&[
    required("particle", &PARTICLE),
    defaulted("scaling", &FLOAT, Preset::Float(1.0)),
    defaulted("speed", &FLOAT, Preset::Float(1.0)),
]);
static WEIGHTED_PARTICLE: Schema = Schema::Record(&[inline(&PARTICLE_INFO), required("weight", &NON_NEGATIVE_INT)]);
static BLOCK_PARTICLES: Schema = list(&WEIGHTED_PARTICLE);
static POSITION_TYPES: Schema = Schema::Enum(&["entity_position", "in_bounding_box"]);
static POSITION_FIELDS: [Field; 3] = [
    required("type", &POSITION_TYPES),
    defaulted("offset", &FLOAT, Preset::Float(0.0)),
    defaulted("scale", &POSITIVE_FLOAT, Preset::Float(1.0)),
];
static POSITION_SOURCE: Schema = Schema::Custom(&PositionSource);
const ZERO_PROVIDER: Preset = Preset::Built(|| Value::Case(0, Box::new(Value::Record(vec![Some(Value::Float(0.0))]))));
static VELOCITY_SOURCE: Schema = Schema::Record(&[defaulted("movement_scale", &FLOAT, Preset::Float(0.0)), defaulted("base", &FLOAT_PROVIDER, ZERO_PROVIDER)]);
static PROPERTIES: Schema = Schema::Map(&Schema::String, &Schema::String);

pub struct CompactSounds;

impl Custom for CompactSounds {
    fn decode<'a>(&self, decoding: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        let listed = decode(decoding, &EMPTY_SOUND_LIST, input);
        calcite_codec::either(listed, || decode(decoding, &SOUND_EVENT, input).map(|sound| Value::List(vec![sound]))).map(calcite_codec::Either::unwrap)
    }

    fn encode(&self, value: &Value) -> Tag {
        match value.items() {
            [single] => encode(&SOUND_EVENT, single),
            items => crate::encode::list(items.iter().map(|item| encode(&SOUND_EVENT, item)).collect()),
        }
    }
}

pub struct PositionSource;

impl Custom for PositionSource {
    fn decode<'a>(&self, decoding: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        json::map(input).flat_map(|members| self.decode_members(decoding, members))
    }

    fn decode_members<'a>(&self, decoding: &Decoding, members: &'a Members) -> DataResult<'a, Value> {
        record(decoding, &POSITION_FIELDS, members).flat_map(|value| {
            if value.at(0).text() == "entity_position" && value.at(2).float() != 1.0 {
                return DataResult::fixed("Cannot scale an entity position coordinate source");
            }
            DataResult::Success(value)
        })
    }

    fn encode(&self, value: &Value) -> Tag {
        encode(&Schema::Record(&POSITION_FIELDS), value)
    }
}

static ENTITY_EFFECTS: Schema = list(&ENTITY_EFFECT);
static LOCATION_EFFECTS: Schema = list(&LOCATION_EFFECT);

static MOB_EFFECT: Schema = Schema::Record(&[
    required("to_apply", &Schema::HolderSet("minecraft:mob_effect")),
    required("min_duration", &LEVEL_BASED_VALUE),
    required("max_duration", &LEVEL_BASED_VALUE),
    required("min_amplifier", &LEVEL_BASED_VALUE),
    required("max_amplifier", &LEVEL_BASED_VALUE),
]);
static AMOUNT: Schema = Schema::Record(&[required("amount", &LEVEL_BASED_VALUE)]);
static DAMAGE: Schema = Schema::Record(&[
    required("min_damage", &LEVEL_BASED_VALUE),
    required("max_damage", &LEVEL_BASED_VALUE),
    required("damage_type", &reference("minecraft:damage_type")),
]);
static EXPLODE: Schema = Schema::Record(&[
    defaulted("attribute_to_user", &Schema::Bool, Preset::Bool(false)),
    optional("damage_type", &reference("minecraft:damage_type")),
    optional("knockback_multiplier", &LEVEL_BASED_VALUE),
    optional("immune_blocks", &Schema::HolderSet("minecraft:block")),
    defaulted("offset", &VEC3, VEC3_ZERO),
    required("radius", &LEVEL_BASED_VALUE),
    defaulted("create_fire", &Schema::Bool, Preset::Bool(false)),
    required("block_interaction", &EXPLOSION_INTERACTION),
    optional("small_particle", &PARTICLE),
    optional("large_particle", &PARTICLE),
    defaulted("block_particles", &BLOCK_PARTICLES, Preset::EmptyList),
    optional("sound", &SOUND_EVENT),
]);
static IGNITE: Schema = Schema::Record(&[required("duration", &LEVEL_BASED_VALUE)]);
static IMPULSE: Schema = Schema::Record(&[
    required("direction", &VEC3),
    required("coordinate_scale", &VEC3),
    required("magnitude", &LEVEL_BASED_VALUE),
]);
static PLAY_SOUND: Schema = Schema::Record(&[required("sound", &SOUNDS), required("volume", &VOLUME), required("pitch", &PITCH)]);
static REPLACE_BLOCK: Schema = Schema::Record(&[
    defaulted("offset", &VEC3I, ZERO),
    optional("predicate", &BLOCK_PREDICATE),
    required("block_state", &BLOCK_STATE_PROVIDER),
    optional("trigger_game_event", &GAME_EVENT),
]);
static REPLACE_DISK: Schema = Schema::Record(&[
    required("radius", &LEVEL_BASED_VALUE),
    required("height", &LEVEL_BASED_VALUE),
    defaulted("offset", &VEC3I, ZERO),
    optional("predicate", &BLOCK_PREDICATE),
    required("block_state", &BLOCK_STATE_PROVIDER),
    optional("trigger_game_event", &GAME_EVENT),
]);
static RUN_FUNCTION: Schema = Schema::Record(&[required("function", &Schema::Identifier)]);
static SET_PROPERTIES: Schema = Schema::Record(&[
    required("properties", &PROPERTIES),
    defaulted("offset", &VEC3I, ZERO),
    optional("trigger_game_event", &GAME_EVENT),
]);
static PARTICLES: Schema = Schema::Record(&[
    required("particle", &PARTICLE),
    required("horizontal_position", &POSITION_SOURCE),
    required("vertical_position", &POSITION_SOURCE),
    required("horizontal_velocity", &VELOCITY_SOURCE),
    required("vertical_velocity", &VELOCITY_SOURCE),
    defaulted("speed", &FLOAT_PROVIDER, ZERO_PROVIDER),
]);
static SUMMON: Schema = Schema::Record(&[
    required("entity", &Schema::HolderSet("minecraft:entity_type")),
    defaulted("join_team", &Schema::Bool, Preset::Bool(false)),
]);
pub static OPERATIONS: Schema = Schema::Enum(&["add_value", "add_multiplied_base", "add_multiplied_total"]);
pub static ATTRIBUTE: Schema = Schema::Record(&[
    required("id", &Schema::Identifier),
    required("attribute", &by_name("minecraft:attribute")),
    required("amount", &LEVEL_BASED_VALUE),
    required("operation", &OPERATIONS),
]);

pub static ENTITY_EFFECT: Schema = Schema::Dispatch(Dispatch {
    key: "type",
    kinds: Kinds::Registry("minecraft:enchantment_entity_effect_type"),
    cases: &[
        case("minecraft:all_of", &Schema::Record(&[required("effects", &ENTITY_EFFECTS)])),
        case("minecraft:apply_mob_effect", &MOB_EFFECT),
        case("minecraft:change_item_damage", &AMOUNT),
        case("minecraft:damage_entity", &DAMAGE),
        case("minecraft:explode", &EXPLODE),
        case("minecraft:ignite", &IGNITE),
        case("minecraft:apply_impulse", &IMPULSE),
        case("minecraft:apply_exhaustion", &AMOUNT),
        case("minecraft:play_sound", &PLAY_SOUND),
        case("minecraft:replace_block", &REPLACE_BLOCK),
        case("minecraft:replace_disk", &REPLACE_DISK),
        case("minecraft:run_function", &RUN_FUNCTION),
        case("minecraft:set_block_properties", &SET_PROPERTIES),
        case("minecraft:spawn_particles", &PARTICLES),
        case("minecraft:summon_entity", &SUMMON),
    ],
});

pub static LOCATION_EFFECT: Schema = Schema::Dispatch(Dispatch {
    key: "type",
    kinds: Kinds::Registry("minecraft:enchantment_location_based_effect_type"),
    cases: &[
        case("minecraft:all_of", &Schema::Record(&[required("effects", &LOCATION_EFFECTS)])),
        case("minecraft:apply_mob_effect", &MOB_EFFECT),
        case("minecraft:attribute", &ATTRIBUTE),
        case("minecraft:change_item_damage", &AMOUNT),
        case("minecraft:damage_entity", &DAMAGE),
        case("minecraft:explode", &EXPLODE),
        case("minecraft:ignite", &IGNITE),
        case("minecraft:apply_impulse", &IMPULSE),
        case("minecraft:apply_exhaustion", &AMOUNT),
        case("minecraft:play_sound", &PLAY_SOUND),
        case("minecraft:replace_block", &REPLACE_BLOCK),
        case("minecraft:replace_disk", &REPLACE_DISK),
        case("minecraft:run_function", &RUN_FUNCTION),
        case("minecraft:set_block_properties", &SET_PROPERTIES),
        case("minecraft:spawn_particles", &PARTICLES),
        case("minecraft:summon_entity", &SUMMON),
    ],
});
