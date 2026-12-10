use super::block_predicates::{BLOCK_PREDICATE, TRUE};
use super::checked::{Validated, vertical};
use super::height_providers::HEIGHT_PROVIDER;
use super::int_providers::IntProvider;
use super::positions::{DIRECTION, VEC3I};
use crate::schema::{DOUBLE, Dispatch, INT, Kinds, POSITIVE_INT, Preset, Schema, case, codec_float_range, codec_int_range, defaulted, list, non_empty_list, required};
use crate::value::Value;

pub const HEIGHTMAP: Schema = Schema::Enum(&["WORLD_SURFACE_WG", "WORLD_SURFACE", "OCEAN_FLOOR_WG", "OCEAN_FLOOR", "MOTION_BLOCKING", "MOTION_BLOCKING_NO_LEAVES"]);
pub const VERTICAL_DIRECTION: Schema = Schema::Custom(&Validated { inner: &DIRECTION, check: vertical });
pub const CHANCE: Schema = codec_float_range(0.0, 1.0);
const OFFSET: Schema = Schema::Custom(&IntProvider::within(-16, 16));
const CUBOID_SIZE: Schema = Schema::Custom(&IntProvider::within(1, 16));
const TRUE_PREDICATE: Preset = Preset::Built(|| Value::Case(TRUE, Box::new(Value::Unit)));
pub static PLACEMENT: Schema = list(&PLACEMENT_MODIFIER);

pub static PLACEMENT_MODIFIER: Schema = Schema::Dispatch(Dispatch {
    key: "type",
    kinds: Kinds::Registry("minecraft:worldgen/placement_modifier_type"),
    cases: &[
        case("minecraft:block_predicate_filter", &Schema::Record(&[required("predicate", &BLOCK_PREDICATE)])),
        case("minecraft:rarity_filter", &Schema::Record(&[required("chance", &POSITIVE_INT)])),
        case("minecraft:random_chance", &Schema::Record(&[required("chance", &CHANCE)])),
        case(
            "minecraft:surface_relative_threshold_filter",
            &Schema::Record(&[
                required("heightmap", &HEIGHTMAP),
                defaulted("min_inclusive", &INT, Preset::Int(i32::MIN)),
                defaulted("max_inclusive", &INT, Preset::Int(i32::MAX)),
            ]),
        ),
        case("minecraft:surface_water_depth_filter", &Schema::Record(&[required("max_water_depth", &INT)])),
        case("minecraft:biome", &Schema::Unit),
        case("minecraft:count", &Schema::Record(&[required("count", &Schema::Custom(&IntProvider::within(0, 4096)))])),
        case(
            "minecraft:noise_based_count",
            &Schema::Record(&[required("noise_to_count_ratio", &INT), required("noise_factor", &DOUBLE), defaulted("noise_offset", &DOUBLE, Preset::Double(0.0))]),
        ),
        case("minecraft:noise_threshold_count", &Schema::Record(&[required("noise_level", &DOUBLE), required("below_noise", &INT), required("above_noise", &INT)])),
        case("minecraft:count_on_every_layer", &Schema::Record(&[required("count", &Schema::Custom(&IntProvider::within(0, 256)))])),
        case(
            "minecraft:cuboid",
            &Schema::Record(&[
                required("xz_size", &CUBOID_SIZE),
                required("y_size", &CUBOID_SIZE),
                defaulted("include_edges", &Schema::Bool, Preset::Bool(true)),
                defaulted("include_interior", &Schema::Bool, Preset::Bool(true)),
            ]),
        ),
        case(
            "minecraft:environment_scan",
            &Schema::Record(&[
                required("direction_of_search", &VERTICAL_DIRECTION),
                required("target_condition", &BLOCK_PREDICATE),
                defaulted("allowed_search_condition", &BLOCK_PREDICATE, TRUE_PREDICATE),
                required("max_steps", &codec_int_range(1, 32)),
            ]),
        ),
        case("minecraft:heightmap", &Schema::Record(&[required("heightmap", &HEIGHTMAP)])),
        case("minecraft:height_range", &Schema::Record(&[required("height", &HEIGHT_PROVIDER)])),
        case("minecraft:in_square", &Schema::Unit),
        case("minecraft:offset", &Schema::Record(&[required("x", &OFFSET), required("y", &OFFSET), required("z", &OFFSET)])),
        case("minecraft:randomly_selected", &Schema::Record(&[required("placements", &non_empty_list(&PLACEMENT_MODIFIER))])),
        case("minecraft:fixed_placement", &Schema::Record(&[required("positions", &non_empty_list(&VEC3I))])),
    ],
});
