use calcite_codec::DataResult;
use calcite_codec::json::{self, Members};
use calcite_java::json::JsonElement;
use calcite_nbt::Tag;

use super::biome::BIOME;
use super::checked::{Validated, non_empty_set};
use super::climate::PARAMETER_POINT;
use super::dimension_type::DIMENSION_TYPE;
use super::noise_settings::NOISE_SETTINGS;
use crate::schema::{
    Dispatch, HolderSetShape, Kinds, Preset, Schema, always, case, codec_int_range, defaulted, holder, lenient_optional, list, required,
};
use crate::decode::{Decoding, record};
use crate::encode::encode;
use crate::schema::{Custom, Field};
use crate::value::Value;

pub const PARAMETER_LIST_REGISTRY: &str = "minecraft:worldgen/multi_noise_biome_source_parameter_list";
pub const PARAMETER_PRESETS: [&str; 2] = ["minecraft:nether", "minecraft:overworld"];
const MAX_FLAT_HEIGHT: i32 = 4064;
const OVERWORLD: &str = "minecraft:overworld";

pub static BIOME_HOLDER: Schema = holder("minecraft:worldgen/biome", &BIOME);
static BIOME_LIST: Schema = Schema::Holders(HolderSetShape { registry: "minecraft:worldgen/biome", inline: &BIOME, always_list: false });

fn known_preset(value: &Value) -> Option<String> {
    let name = value.text();
    (!PARAMETER_PRESETS.contains(&name)).then(|| format!("Unknown preset: {name}"))
}

pub static PARAMETER_LIST_DIRECT: Schema =
    Schema::Record(&[required("preset", &Schema::Custom(&Validated { inner: &Schema::Identifier, check: known_preset }))]);
static PARAMETER_LIST: Schema = holder(PARAMETER_LIST_REGISTRY, &PARAMETER_LIST_DIRECT);

static CLIMATE_ENTRY: Schema = Schema::Record(&[required("parameters", &PARAMETER_POINT), required("biome", &BIOME_HOLDER)]);
static CLIMATE_LIST: Schema = Schema::Custom(&Validated { inner: &list(&CLIMATE_ENTRY), check: non_empty_set });
static CLIMATE_ENTRIES: Schema = Schema::Custom(&Validated { inner: &CLIMATE_LIST, check: no_full_overlap });

fn quantize(value: &Value) -> i64 {
    (value.float() * 10000.0) as i64
}

fn climate_space(entry: &Value) -> ([[i64; 2]; 6], i64) {
    let point = entry.at(0);
    let space = std::array::from_fn(|axis| {
        let items = point.at(axis).items();
        [quantize(&items[0]), quantize(&items[1])]
    });
    (space, quantize(point.at(6)))
}

fn same_biome(first: &Value, second: &Value) -> bool {
    matches!((first, second), (Value::Reference(a), Value::Reference(b)) if a == b)
}

fn no_full_overlap(value: &Value) -> Option<String> {
    let entries = value.items();
    let spaces: Vec<_> = entries.iter().map(climate_space).collect();
    for first in 0..entries.len() {
        for second in first + 1..entries.len() {
            let ((first_space, first_offset), (second_space, second_offset)) = (&spaces[first], &spaces[second]);
            let overlapping = first_space
                .iter()
                .zip(second_space)
                .all(|(a, b)| a == b || a[0].max(b[0]) < a[1].min(b[1]));
            if !same_biome(entries[first].at(1), entries[second].at(1)) && first_offset == second_offset && overlapping {
                return Some(format!("Entries {first} and {second} overlap in all noise parameters"));
            }
        }
    }
    None
}
static MULTI_NOISE_DIRECT: [Field; 1] = [required("biomes", &CLIMATE_ENTRIES)];
static MULTI_NOISE_PRESET: [Field; 1] = [required("preset", &PARAMETER_LIST)];

pub struct MapEither {
    pub first: &'static [Field],
    pub second: &'static [Field],
}

impl Custom for MapEither {
    fn decode<'a>(&self, decoding: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        json::map(input).flat_map(|members| self.decode_members(decoding, members))
    }

    fn decode_members<'a>(&self, decoding: &Decoding, members: &'a Members) -> DataResult<'a, Value> {
        calcite_codec::either(record(decoding, self.first, members), || record(decoding, self.second, members)).map(|found| match found {
            calcite_codec::Either::Left(value) => Value::First(Box::new(value)),
            calcite_codec::Either::Right(value) => Value::Second(Box::new(value)),
        })
    }

    fn encode(&self, value: &Value) -> Tag {
        match value {
            Value::First(inner) => encode(&Schema::Record(self.first), inner),
            Value::Second(inner) => encode(&Schema::Record(self.second), inner),
            other => panic!("a map either is one of its sides, not {other:?}"),
        }
    }
}

pub static BIOME_SOURCE: Schema = Schema::Dispatch(Dispatch {
    key: "type",
    kinds: Kinds::Registry("minecraft:worldgen/biome_source"),
    cases: &[
        case(
            "minecraft:checkerboard",
            &Schema::Record(&[required("biomes", &BIOME_LIST), defaulted("scale", &codec_int_range(0, 62), Preset::Int(2))]),
        ),
        case("minecraft:fixed", &Schema::Record(&[required("biome", &BIOME_HOLDER)])),
        case("minecraft:multi_noise", &Schema::Custom(&MapEither { first: &MULTI_NOISE_DIRECT, second: &MULTI_NOISE_PRESET })),
        case("minecraft:the_end", &Schema::Unit),
    ],
});

static LAYER: Schema = Schema::Record(&[required("height", &codec_int_range(0, MAX_FLAT_HEIGHT)), required("block", &crate::schema::by_name("minecraft:block"))]);

static FLAT_FIELDS: Schema = Schema::Record(&[
    lenient_optional("structure_overrides", &Schema::HolderSet("minecraft:worldgen/structure_set")),
    required("layers", &list(&LAYER)),
    always("lakes", &Schema::Bool, Preset::Bool(false)),
    always("features", &Schema::Bool, Preset::Bool(false)),
    lenient_optional("biome", &BIOME_HOLDER),
]);

fn layer_heights(value: &Value) -> Option<String> {
    let total: i64 = value.at(1).items().iter().map(|layer| i64::from(layer.at(0).int())).sum();
    (total > i64::from(MAX_FLAT_HEIGHT)).then(|| format!("Sum of layer heights is > {MAX_FLAT_HEIGHT}"))
}

const FLAT_BIOME: usize = 4;
const UNKNOWN_BIOME: &str = "Unknown biome, defaulting to plains";

pub struct FlatSettings;

impl Custom for FlatSettings {
    fn decode<'a>(&self, decoding: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        crate::decode::decode(decoding, &FLAT_FIELDS, input).flat_map(|value| {
            if value.field(FLAT_BIOME).is_none() {
                decoding.logged.borrow_mut().push(UNKNOWN_BIOME.to_owned());
            }
            match layer_heights(&value) {
                None => DataResult::Success(value),
                Some(message) => DataResult::error(move || message).with_partial(value),
            }
        })
    }

    fn encode(&self, value: &Value) -> Tag {
        encode(&FLAT_FIELDS, value)
    }
}

pub static FLAT_SETTINGS: Schema = Schema::Custom(&FlatSettings);

pub static CHUNK_GENERATOR: Schema = Schema::Dispatch(Dispatch {
    key: "type",
    kinds: Kinds::Registry("minecraft:worldgen/chunk_generator"),
    cases: &[
        case("minecraft:debug", &Schema::Unit),
        case("minecraft:flat", &Schema::Record(&[required("settings", &FLAT_SETTINGS)])),
        case(
            "minecraft:noise",
            &Schema::Record(&[required("biome_source", &BIOME_SOURCE), required("settings", &holder("minecraft:worldgen/noise_settings", &NOISE_SETTINGS))]),
        ),
    ],
});

pub static LEVEL_STEM: Schema =
    Schema::Record(&[required("type", &holder("minecraft:dimension_type", &DIMENSION_TYPE)), required("generator", &CHUNK_GENERATOR)]);

fn require_overworld(value: &Value) -> Option<String> {
    let Value::Map(dimensions) = value.at(0) else {
        return Some("Missing overworld dimension".to_owned());
    };
    (!dimensions.iter().any(|(name, _)| name.text() == OVERWORLD)).then(|| "Missing overworld dimension".to_owned())
}

static WORLD_PRESET_FIELDS: Schema = Schema::Record(&[required("dimensions", &Schema::Map(&Schema::Identifier, &LEVEL_STEM))]);
pub static WORLD_PRESET_DIRECT: Schema = Schema::Custom(&Validated { inner: &WORLD_PRESET_FIELDS, check: require_overworld });

fn not_air(value: &Value) -> Option<String> {
    (value.text() == "minecraft:air").then(|| "Item must not be minecraft:air".to_owned())
}

static DISPLAY_ITEM: Schema = Schema::Custom(&Validated { inner: &crate::schema::by_name("minecraft:item"), check: not_air });
pub static FLAT_PRESET_DIRECT: Schema = Schema::Record(&[required("display", &DISPLAY_ITEM), required("settings", &FLAT_SETTINGS)]);
