use super::block_predicates::{BLOCK_PREDICATE, TRUE};
use super::block_states::BLOCK_STATE;
use super::checked::{Checked, Validated, non_empty_set};
use super::features::{PLACED_FEATURE, PLACED_LIST};
use super::int_providers::{INT_PROVIDER, NON_NEGATIVE_INT_PROVIDER, POSITIVE_INT_PROVIDER};
use super::placements::{CHANCE, VERTICAL_DIRECTION};
use super::positions::{DIRECTION, VEC3I};
use super::rule_tests::RULE_TEST;
use super::state_providers::BLOCK_STATE_PROVIDER;
use super::tree_parts::{FEATURE_SIZE, FOLIAGE_PLACER, ROOT_PLACER, TREE_DECORATOR};
use super::trees::TRUNK_PLACER;
use crate::schema::{
    Field, INT, NON_NEGATIVE_INT, POSITIVE_INT, Preset, Schema, codec_double_range, codec_float_range, codec_int_range, defaulted, float_range, int_range, lenient, list,
    non_empty_list, optional, required,
};
use crate::value::Value;

pub const BLOCKS: Schema = Schema::HolderSet("minecraft:block");
pub static NON_EMPTY_PLACED: Schema = Schema::Custom(&Validated { inner: &PLACED_LIST, check: non_empty_set });
const TRUE_PREDICATE: Preset = Preset::Built(|| Value::Case(TRUE, Box::new(Value::Unit)));
const LAYER: Schema = codec_double_range(0.01, 50.0);
const GEODE_CHANCE: Schema = codec_double_range(0.0, 1.0);
use super::processors::PROCESSOR_LIST as PROCESSORS;
const UNIFORM_4_5: Preset = Preset::Built(|| uniform(4, 5));
const UNIFORM_3_4: Preset = Preset::Built(|| uniform(3, 4));
const UNIFORM_1_2: Preset = Preset::Built(|| uniform(1, 2));
const ALL_ROTATIONS: Preset = Preset::Built(|| {
    Value::List(["none", "clockwise_90", "180", "counterclockwise_90"].into_iter().map(|rotation| Value::String(rotation.to_owned())).collect())
});

fn uniform(min: i32, max: i32) -> Value {
    Value::Case(1, Box::new(Value::Record(vec![Some(Value::Int(min)), Some(Value::Int(max))])))
}

static REPLACEMENT: Schema = Schema::Record(&[required("target", &RULE_TEST), required("state", &BLOCK_STATE)]);
pub static ORE: Schema = Schema::Record(&[
    required("targets", &list(&REPLACEMENT)),
    required("size", &codec_int_range(0, 64)),
    required("discard_chance_on_air_exposure", &CHANCE),
]);
pub static REPLACE_SINGLE_BLOCK: Schema = Schema::Record(&[required("targets", &list(&REPLACEMENT))]);

static COLUMN_LAYER: Schema = Schema::Record(&[required("height", &NON_NEGATIVE_INT_PROVIDER), required("provider", &BLOCK_STATE_PROVIDER)]);
pub static BLOCK_COLUMN: Schema = Schema::Record(&[
    required("layers", &list(&COLUMN_LAYER)),
    required("direction", &DIRECTION),
    required("allowed_placement", &BLOCK_PREDICATE),
    required("prioritize_tip", &Schema::Bool),
]);

static END_SPIKE: Schema = Schema::Record(&[
    defaulted("centerX", &INT, Preset::Int(0)),
    defaulted("centerZ", &INT, Preset::Int(0)),
    defaulted("radius", &INT, Preset::Int(0)),
    defaulted("height", &INT, Preset::Int(0)),
    defaulted("guarded", &Schema::Bool, Preset::Bool(false)),
]);
pub static END_SPIKES: Schema = Schema::Record(&[
    required("spikes", &list(&END_SPIKE)),
    defaulted("crystal_invulnerable", &Schema::Bool, Preset::Bool(false)),
    optional("crystal_beam_target", &VEC3I),
]);

static FOSSIL_FIELDS: [Field; 5] = [
    required("fossil_structures", &non_empty_list(&Schema::Identifier)),
    required("overlay_structures", &non_empty_list(&Schema::Identifier)),
    required("fossil_processors", &PROCESSORS),
    required("overlay_processors", &PROCESSORS),
    required("max_empty_corners_allowed", &codec_int_range(0, 7)),
];
pub static FOSSIL: Schema = Schema::Custom(&Checked { fields: &FOSSIL_FIELDS, check: fossil });

fn fossil(value: &Value) -> Option<String> {
    (value.at(0).items().len() != value.at(1).items().len()).then(|| "Fossil structure lists must be equal lengths".to_owned())
}

static GEODE_BLOCKS: Schema = Schema::Record(&[
    required("filling_provider", &BLOCK_STATE_PROVIDER),
    required("inner_layer_provider", &BLOCK_STATE_PROVIDER),
    required("alternate_inner_layer_provider", &BLOCK_STATE_PROVIDER),
    required("middle_layer_provider", &BLOCK_STATE_PROVIDER),
    required("outer_layer_provider", &BLOCK_STATE_PROVIDER),
    required("inner_placements", &non_empty_list(&BLOCK_STATE)),
    required("cannot_replace", &BLOCKS),
    required("invalid_blocks", &BLOCKS),
]);
static GEODE_LAYERS: Schema = Schema::Record(&[
    defaulted("filling", &LAYER, Preset::Double(1.7)),
    defaulted("inner_layer", &LAYER, Preset::Double(2.2)),
    defaulted("middle_layer", &LAYER, Preset::Double(3.2)),
    defaulted("outer_layer", &LAYER, Preset::Double(4.2)),
]);
static GEODE_CRACK: Schema = Schema::Record(&[
    defaulted("generate_crack_chance", &GEODE_CHANCE, Preset::Double(1.0)),
    defaulted("base_crack_size", &codec_double_range(0.0, 5.0), Preset::Double(2.0)),
    defaulted("crack_point_offset", &codec_int_range(0, 10), Preset::Int(2)),
]);
pub static GEODE: Schema = Schema::Record(&[
    required("blocks", &GEODE_BLOCKS),
    required("layers", &GEODE_LAYERS),
    required("crack", &GEODE_CRACK),
    defaulted("use_potential_placements_chance", &GEODE_CHANCE, Preset::Double(0.35)),
    defaulted("use_alternate_layer0_chance", &GEODE_CHANCE, Preset::Double(0.0)),
    defaulted("placements_require_layer0_alternate", &Schema::Bool, Preset::Bool(true)),
    defaulted("outer_wall_distance", &int_provider!(1, 20), UNIFORM_4_5),
    defaulted("distribution_points", &int_provider!(1, 20), UNIFORM_3_4),
    defaulted("point_offset", &int_provider!(0, 10), UNIFORM_1_2),
    defaulted("min_gen_offset", &INT, Preset::Int(-16)),
    defaulted("max_gen_offset", &INT, Preset::Int(16)),
    defaulted("noise_multiplier", &GEODE_CHANCE, Preset::Double(0.05)),
    required("invalid_blocks_threshold", &INT),
]);

pub static HUGE_MUSHROOM: Schema = Schema::Record(&[
    required("cap_provider", &BLOCK_STATE_PROVIDER),
    required("stem_provider", &BLOCK_STATE_PROVIDER),
    defaulted("foliage_radius", &INT, Preset::Int(2)),
    required("can_place_on", &BLOCK_PREDICATE),
]);

pub static LARGE_SPELEOTHEM: Schema = Schema::Record(&[
    required("base_block", &BLOCK_STATE),
    required("replaceable_blocks", &BLOCKS),
    defaulted("floor_to_ceiling_search_range", &codec_int_range(1, 512), Preset::Int(30)),
    required("column_radius", &int_provider!(1, 16)),
    required("height_scale", &float_provider!(0.0, 20.0)),
    required("max_column_radius_to_cave_height_ratio", &codec_float_range(0.1, 1.0)),
    required("stalactite_bluntness", &float_provider!(0.1, 10.0)),
    required("stalagmite_bluntness", &float_provider!(0.1, 10.0)),
    required("wind_speed", &float_provider!(0.0, 2.0)),
    required("min_radius_for_wind", &codec_int_range(0, 100)),
    required("min_bluntness_for_wind", &codec_float_range(0.0, 5.0)),
]);

pub static MULTIFACE_GROWTH: Schema = Schema::Record(&[
    required("block", &Schema::Custom(&crate::codecs::feature_parts::Multiface)),
    defaulted("search_range", &codec_int_range(1, 64), Preset::Int(10)),
    defaulted("can_place_on_floor", &Schema::Bool, Preset::Bool(false)),
    defaulted("can_place_on_ceiling", &Schema::Bool, Preset::Bool(false)),
    defaulted("can_place_on_wall", &Schema::Bool, Preset::Bool(false)),
    defaulted("chance_of_spreading", &CHANCE, Preset::Float(0.5)),
    required("can_be_placed_on", &BLOCKS),
]);

pub static NEIGHBOR_SPREAD: Schema = Schema::Record(&[
    required("block", &BLOCK_STATE_PROVIDER),
    required("accepted_neighbors", &BLOCKS),
    required("can_replace", &BLOCK_PREDICATE),
    required("attempts", &int_provider!(1, 3000)),
    required("xz_offset", &int_provider!(-16, 16)),
    required("y_offset", &int_provider!(-16, 16)),
]);

static WEIGHTED_PLACED: Schema = Schema::Record(&[required("feature", &PLACED_FEATURE), required("chance", &CHANCE)]);
pub static RANDOM_SELECTOR: Schema = Schema::Record(&[required("features", &list(&WEIGHTED_PLACED)), required("default", &PLACED_FEATURE)]);

pub static ROOT_SYSTEM: Schema = Schema::Record(&[
    required("feature", &PLACED_FEATURE),
    required("required_vertical_space_for_tree", &codec_int_range(1, 64)),
    required("level_test_distance", &codec_int_range(0, 16)),
    required("max_level_deviation", &codec_int_range(0, 64)),
    required("root_radius", &codec_int_range(1, 64)),
    required("root_replaceable", &BLOCKS),
    required("root_state_provider", &BLOCK_STATE_PROVIDER),
    required("root_placement_attempts", &codec_int_range(1, 256)),
    required("root_column_max_height", &codec_int_range(1, 4096)),
    required("hanging_root_radius", &codec_int_range(1, 64)),
    required("hanging_roots_vertical_span", &codec_int_range(1, 16)),
    required("hanging_root_state_provider", &BLOCK_STATE_PROVIDER),
    required("hanging_root_placement_attempts", &codec_int_range(1, 256)),
    required("allowed_vertical_water_for_tree", &codec_int_range(1, 64)),
    required("allowed_tree_position", &BLOCK_PREDICATE),
]);

pub static PILLAR: Schema = Schema::Record(&[
    required("block", &BLOCK_STATE_PROVIDER),
    defaulted("can_replace", &BLOCK_PREDICATE, TRUE_PREDICATE),
    required("direction", &VERTICAL_DIRECTION),
    defaulted("chance_to_continue", &CHANCE, Preset::Float(1.0)),
    optional("cap_feature", &PLACED_FEATURE),
]);

pub static SPELEOTHEM_CLUSTER: Schema = Schema::Record(&[
    required("base_block", &BLOCK_STATE),
    required("pointed_block", &BLOCK_STATE),
    required("replaceable_blocks", &BLOCKS),
    required("floor_to_ceiling_search_range", &codec_int_range(1, 512)),
    required("height", &int_provider!(1, 128)),
    required("radius", &int_provider!(1, 128)),
    required("max_stalagmite_stalactite_height_diff", &codec_int_range(0, 64)),
    required("height_deviation", &codec_int_range(1, 64)),
    required("speleothem_block_layer_thickness", &int_provider!(0, 128)),
    required("density", &float_provider!(0.0, 2.0)),
    required("wetness", &float_provider!(0.0, 2.0)),
    required("chance_of_speleothem_at_max_distance_from_center", &CHANCE),
    required("max_distance_from_edge_affecting_chance_of_speleothem", &codec_int_range(1, 64)),
    required("max_distance_from_center_affecting_height_bias", &codec_int_range(1, 64)),
    defaulted("placement_options", &CLUSTER_PLACEMENT, DEFAULT_CLUSTER_PLACEMENT),
]);

static CLUSTER_PLACEMENT: Schema = Schema::Record(&[
    required("placement_mode", &Schema::Enum(&["floor_and_ceiling", "floor_only", "ceiling_only"])),
    required("base_block_transformer", &Schema::Enum(&["none", "set_attached"])),
    required("allow_water_placement", &Schema::Bool),
]);
const DEFAULT_CLUSTER_PLACEMENT: Preset = Preset::Built(|| {
    Value::Record(vec![
        Some(Value::String("floor_and_ceiling".to_owned())),
        Some(Value::String("none".to_owned())),
        Some(Value::Bool(true)),
    ])
});

pub static CREVASSE: Schema = Schema::Record(&[
    required("max_width", &int_range(2, 8)),
    required("max_length", &int_range(4, 16)),
    required("min_footprint", &int_range(1, 32)),
    required("cursor_surface_search_range", &POSITIVE_INT),
    required("column_surface_search_range", &POSITIVE_INT),
    required("twistiness", &float_range(0.0, 16.0)),
    required("tapering", &float_range(0.0, 1.0)),
    required("turn_factor", &float_range(0.0, 1.0)),
    required("carve_depth", &POSITIVE_INT_PROVIDER),
    required("fill_depth", &POSITIVE_INT_PROVIDER),
    required("surface_block", &BLOCK_STATE_PROVIDER),
    required("fill_block", &BLOCK_STATE_PROVIDER),
    required("carvable_blocks", &BLOCK_PREDICATE),
    required("acceptable_barrier", &BLOCK_PREDICATE),
]);

pub static SPELEOTHEM: Schema = Schema::Record(&[
    required("base_block", &BLOCK_STATE),
    required("pointed_block", &BLOCK_STATE),
    required("replaceable_blocks", &BLOCKS),
    defaulted("chance_of_taller_generation", &CHANCE, Preset::Float(0.2)),
    defaulted("chance_of_directional_spread", &CHANCE, Preset::Float(0.7)),
    defaulted("chance_of_spread_radius2", &CHANCE, Preset::Float(0.5)),
    defaulted("chance_of_spread_radius3", &CHANCE, Preset::Float(0.5)),
]);

pub static SPRING: Schema = Schema::Record(&[
    required("state", &Schema::Custom(&crate::codecs::feature_parts::FluidState)),
    defaulted("requires_block_below", &Schema::Bool, Preset::Bool(true)),
    defaulted("rock_count", &INT, Preset::Int(4)),
    defaulted("hole_count", &INT, Preset::Int(1)),
    required("valid_blocks", &BLOCKS),
]);

pub static STEPPED_COLUMNS: Schema = Schema::Record(&[
    required("block", &BLOCK_STATE_PROVIDER),
    required("continue_through", &BLOCK_PREDICATE),
    required("can_replace", &BLOCK_PREDICATE),
    required("cannot_place_on", &BLOCKS),
    required("cluster_reach", &int_provider!(0, 13)),
    required("column_count", &int_provider!(1, 150)),
    required("column_reach", &int_provider!(0, 3)),
    required("height", &int_provider!(1, 10)),
]);

static TEMPLATE_ENTRY: Schema = Schema::Record(&[
    required("id", &Schema::Identifier),
    defaulted("rotations", &list(&Schema::Enum(&["none", "clockwise_90", "180", "counterclockwise_90"])), ALL_ROTATIONS),
]);
static WEIGHTED_TEMPLATE: Schema = Schema::Record(&[required("data", &TEMPLATE_ENTRY), required("weight", &NON_NEGATIVE_INT)]);
pub static TEMPLATE: Schema = Schema::Record(&[required("templates", &list(&WEIGHTED_TEMPLATE)), optional("processors", &PROCESSORS)]);

pub static TREE: Schema = Schema::Record(&[
    required("trunk_provider", &BLOCK_STATE_PROVIDER),
    required("trunk_placer", &TRUNK_PLACER),
    required("foliage_provider", &BLOCK_STATE_PROVIDER),
    required("foliage_placer", &FOLIAGE_PLACER),
    optional("root_placer", &ROOT_PLACER),
    required("minimum_size", &FEATURE_SIZE),
    required("decorators", &list(&TREE_DECORATOR)),
    lenient("ignore_vines", &Schema::Bool, Preset::Bool(false)),
    required("below_trunk_provider", &BLOCK_STATE_PROVIDER),
]);

pub static FALLEN_TREE: Schema = Schema::Record(&[
    required("trunk_provider", &BLOCK_STATE_PROVIDER),
    required("log_length", &int_provider!(0, 16)),
    required("stump_decorators", &list(&TREE_DECORATOR)),
    required("log_decorators", &list(&TREE_DECORATOR)),
]);

pub static VEGETATION_PATCH: Schema = Schema::Record(&[
    required("replaceable", &BLOCKS),
    required("ground_state", &BLOCK_STATE_PROVIDER),
    required("vegetation_feature", &PLACED_FEATURE),
    required("surface", &Schema::Enum(&["ceiling", "floor"])),
    required("depth", &int_provider!(1, 128)),
    required("extra_bottom_block_chance", &CHANCE),
    required("vertical_range", &codec_int_range(1, 256)),
    required("vegetation_chance", &CHANCE),
    required("xz_radius", &INT_PROVIDER),
    required("extra_edge_column_chance", &CHANCE),
]);

pub static WEIGHTED_SELECTOR: Schema = Schema::Record(&[required("features", &list(&WEIGHTED_FEATURE))]);
static WEIGHTED_FEATURE: Schema = Schema::Record(&[required("data", &PLACED_FEATURE), required("weight", &NON_NEGATIVE_INT)]);
