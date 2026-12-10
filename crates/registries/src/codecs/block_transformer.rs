use super::common::SOUND_EVENT;
use super::positions::DIRECTION;
use super::state_providers::BLOCK_STATE_PROVIDER;
use crate::schema::{ListShape, NON_NEGATIVE_INT, Preset, Schema, defaulted, list, optional, required};

const PARTICLES: Schema = Schema::Enum(&["none", "scrape", "wax_on", "wax_off"]);
const DROP_STRATEGIES: Schema = Schema::Enum(&["clicked_face", "from_middle"]);
const TRANSFORM_TYPES: Schema = Schema::Enum(&["single_block", "copper_chest"]);
const FACES: Schema = list(&DIRECTION);

pub const TRANSFORM: Schema = Schema::Record(&[
    required("block_state_provider", &BLOCK_STATE_PROVIDER),
    optional("sound", &SOUND_EVENT),
    defaulted("particle", &PARTICLES, Preset::Str("none")),
    defaulted("disallowed_faces", &FACES, Preset::EmptyList),
    optional("loot", &Schema::Identifier),
    defaulted("drop_strategy", &DROP_STRATEGIES, Preset::Str("from_middle")),
    defaulted("update_from_neighbors", &Schema::Bool, Preset::Bool(true)),
    defaulted("transform_type", &TRANSFORM_TYPES, Preset::Str("single_block")),
    defaulted("consume_on_use", &Schema::Bool, Preset::Bool(true)),
    defaulted("item_damage_per_use", &NON_NEGATIVE_INT, Preset::Int(0)),
]);

pub const BLOCK_TRANSFORMER: Schema = Schema::List(ListShape { element: &TRANSFORM, min: 1, max: 200 });
