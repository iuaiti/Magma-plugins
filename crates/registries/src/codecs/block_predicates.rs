use calcite_codec::json::{self, Members};
use calcite_codec::DataResult;
use calcite_java::json::JsonElement;
use calcite_nbt::Tag;

use super::block_states::BLOCK_STATE;
use super::placements::HEIGHTMAP;
use super::positions::{DIRECTION, OFFSET_16, VEC3I, VERTICAL_ANCHOR, ZERO};
use super::predicates::STATE_PROPERTIES;
use crate::decode::{Decoding, record};
use crate::encode::encode;
use crate::schema::{Custom, Dispatch, Field, Kinds, Preset, Schema, case, defaulted, list, required};
use crate::value::Value;

pub const MATCHING_BLOCKS: u16 = 0;
pub const MATCHING_BLOCK_TAG: u16 = 1;
pub const MATCHING_FLUIDS: u16 = 2;
pub const MATCHING_BIOMES: u16 = 3;
pub const HAS_STURDY_FACE: u16 = 4;
pub const SOLID: u16 = 5;
pub const REPLACEABLE: u16 = 6;
pub const WOULD_SURVIVE: u16 = 7;
pub const INSIDE_WORLD_BOUNDS: u16 = 8;
pub const ANY_OF: u16 = 9;
pub const ALL_OF: u16 = 10;
pub const NOT: u16 = 11;
pub const TRUE: u16 = 12;
pub const UNOBSTRUCTED: u16 = 13;
pub const HEIGHT_RANGE: u16 = 14;
pub const VOLUME_MATCH: u16 = 15;
pub const BELOW_HEIGHTMAP: u16 = 16;

const ANY_FLUID_STATE: Preset = Preset::Built(|| Value::Map(Vec::new()));

const OFFSET: Field = defaulted("offset", &OFFSET_16, ZERO);
static PREDICATES: Schema = list(&BLOCK_PREDICATE);
static VOLUME_FIELDS: [Field; 3] = [required("min", &OFFSET_16), required("max", &OFFSET_16), required("match", &BLOCK_PREDICATE)];

pub static BLOCK_PREDICATE: Schema = Schema::Dispatch(Dispatch {
    key: "type",
    kinds: Kinds::Registry("minecraft:block_predicate_type"),
    cases: &[
        case("minecraft:matching_blocks", &Schema::Record(&[OFFSET, required("blocks", &Schema::HolderSet("minecraft:block"))])),
        case("minecraft:matching_block_tag", &Schema::Record(&[OFFSET, required("tag", &Schema::Identifier)])),
        case(
            "minecraft:matching_fluids",
            &Schema::Record(&[OFFSET, required("fluids", &Schema::HolderSet("minecraft:fluid")), defaulted("state", &STATE_PROPERTIES, ANY_FLUID_STATE)]),
        ),
        case("minecraft:matching_biomes", &Schema::Record(&[required("biomes", &Schema::HolderSet("minecraft:worldgen/biome"))])),
        case("minecraft:has_sturdy_face", &Schema::Record(&[OFFSET, required("direction", &DIRECTION)])),
        case("minecraft:solid", &Schema::Record(&[OFFSET])),
        case("minecraft:replaceable", &Schema::Record(&[OFFSET])),
        case("minecraft:would_survive", &Schema::Record(&[OFFSET, required("state", &BLOCK_STATE)])),
        case("minecraft:inside_world_bounds", &Schema::Record(&[OFFSET])),
        case("minecraft:any_of", &Schema::Record(&[required("predicates", &PREDICATES)])),
        case("minecraft:all_of", &Schema::Record(&[required("predicates", &PREDICATES)])),
        case("minecraft:not", &Schema::Record(&[required("predicate", &BLOCK_PREDICATE)])),
        case("minecraft:true", &Schema::Unit),
        case("minecraft:unobstructed", &Schema::Record(&[defaulted("offset", &VEC3I, ZERO)])),
        case("minecraft:height_range", &Schema::Record(&[required("min_inclusive", &VERTICAL_ANCHOR), required("max_inclusive", &VERTICAL_ANCHOR)])),
        case("minecraft:volume_match", &Schema::Custom(&VolumeMatch)),
        case("minecraft:below_heightmap", &Schema::Record(&[required("heightmap", &HEIGHTMAP)])),
    ],
});

pub struct VolumeMatch;

impl Custom for VolumeMatch {
    fn decode<'a>(&self, decoding: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        json::map(input).flat_map(|members| self.decode_members(decoding, members))
    }

    fn decode_members<'a>(&self, decoding: &Decoding, members: &'a Members) -> DataResult<'a, Value> {
        record(decoding, &VOLUME_FIELDS, members).flat_map(|value| {
            let axes = |index: usize| -> Vec<i32> { value.at(index).items().iter().map(Value::int).collect() };
            let (min, max) = (axes(0), axes(1));
            if min.iter().zip(&max).all(|(low, high)| low <= high) {
                DataResult::Success(value)
            } else {
                DataResult::fixed("min bound cannot be larger than max bound")
            }
        })
    }

    fn encode(&self, value: &Value) -> Tag {
        encode(&Schema::Record(&VOLUME_FIELDS), value)
    }
}
