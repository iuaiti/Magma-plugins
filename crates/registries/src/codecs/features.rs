use super::block_predicates::BLOCK_PREDICATE;
use super::block_states::BLOCK_STATE;
use super::feature_configs::*;
use super::placements::{CHANCE, PLACEMENT};
use super::positions::VEC3I;
use super::state_providers::BLOCK_STATE_PROVIDER;
use crate::schema::{Dispatch, HolderSetShape, Kinds, Preset, Schema, case, codec_int_range, defaulted, holder, optional, required};

pub const FEATURE_REGISTRY: &str = "minecraft:worldgen/feature";
pub const PLACED_REGISTRY: &str = "minecraft:worldgen/placed_feature";

pub static FEATURE: Schema = holder(FEATURE_REGISTRY, &FEATURE_DIRECT);
pub static PLACED_FEATURE: Schema = holder(PLACED_REGISTRY, &PLACED_FEATURE_DIRECT);
pub static PLACED_LIST: Schema = Schema::Holders(HolderSetShape { registry: PLACED_REGISTRY, inline: &PLACED_FEATURE_DIRECT, always_list: false });
pub static PLACED_STEP: Schema = Schema::Holders(HolderSetShape { registry: PLACED_REGISTRY, inline: &PLACED_FEATURE_DIRECT, always_list: true });
pub static PLACED_FEATURE_DIRECT: Schema = Schema::Record(&[required("feature", &FEATURE), required("placement", &PLACEMENT)]);

static PREDICATED_STATE: Schema = Schema::Record(&[required("state", &BLOCK_STATE), required("can_place_on", &BLOCK_PREDICATE)]);
static PLACED_ONE: Schema = Schema::Record(&[required("feature", &PLACED_FEATURE)]);
static FEATURES: Schema = Schema::Record(&[required("features", &NON_EMPTY_PLACED)]);

pub static FEATURE_DIRECT: Schema = Schema::Dispatch(Dispatch {
    key: "type",
    kinds: Kinds::Registry("minecraft:worldgen/feature_type"),
    cases: &[
        case("minecraft:bamboo", &Schema::Record(&[required("probability", &CHANCE)])),
        case("minecraft:block_blob", &PREDICATED_STATE),
        case("minecraft:block_column", &BLOCK_COLUMN),
        case("minecraft:block_pile", &Schema::Record(&[required("state_provider", &BLOCK_STATE_PROVIDER)])),
        case("minecraft:blue_ice", &Schema::Unit),
        case("minecraft:bonus_chest", &Schema::Unit),
        case("minecraft:chorus_plant", &Schema::Unit),
        case("minecraft:coral_claw", &PLACED_ONE),
        case("minecraft:coral_tree", &PLACED_ONE),
        case("minecraft:crevasse", &CREVASSE),
        case(
            "minecraft:delta_feature",
            &Schema::Record(&[
                required("contents", &BLOCK_STATE),
                required("rim", &BLOCK_STATE),
                required("size", &int_provider!(0, 16)),
                required("rim_size", &int_provider!(0, 16)),
            ]),
        ),
        case(
            "minecraft:disk",
            &Schema::Record(&[
                required("state_provider", &BLOCK_STATE_PROVIDER),
                required("target", &BLOCK_PREDICATE),
                required("radius", &int_provider!(0, 8)),
                required("half_height", &codec_int_range(0, 4)),
            ]),
        ),
        case("minecraft:end_gateway", &Schema::Record(&[optional("exit", &VEC3I), required("exact", &Schema::Bool)])),
        case("minecraft:end_island", &Schema::Unit),
        case("minecraft:end_platform", &Schema::Unit),
        case("minecraft:end_podium", &Schema::Record(&[defaulted("active", &Schema::Bool, Preset::Bool(false))])),
        case("minecraft:end_spike", &END_SPIKES),
        case("minecraft:fallen_tree", &FALLEN_TREE),
        case("minecraft:fill_layer", &Schema::Record(&[required("height", &codec_int_range(0, 4064)), required("state", &BLOCK_STATE)])),
        case("minecraft:fossil", &FOSSIL),
        case("minecraft:freeze_top_layer", &Schema::Unit),
        case("minecraft:geode", &GEODE),
        case("minecraft:huge_brown_mushroom", &HUGE_MUSHROOM),
        case(
            "minecraft:huge_fungus",
            &Schema::Record(&[
                required("valid_base_block", &BLOCK_STATE),
                required("stem_state", &BLOCK_STATE),
                required("hat_state", &BLOCK_STATE),
                required("decor_state", &BLOCK_STATE),
                required("replaceable_blocks", &BLOCK_PREDICATE),
                defaulted("planted", &Schema::Bool, Preset::Bool(false)),
            ]),
        ),
        case("minecraft:huge_red_mushroom", &HUGE_MUSHROOM),
        case("minecraft:iceberg", &Schema::Record(&[required("state", &BLOCK_STATE)])),
        case(
            "minecraft:lake",
            &Schema::Record(&[
                required("fluid", &BLOCK_STATE_PROVIDER),
                required("barrier", &BLOCK_STATE_PROVIDER),
                required("can_place_feature", &BLOCK_PREDICATE),
                required("can_replace_with_air_or_fluid", &BLOCK_PREDICATE),
                required("can_replace_with_barrier", &BLOCK_PREDICATE),
            ]),
        ),
        case("minecraft:large_speleothem", &LARGE_SPELEOTHEM),
        case("minecraft:monster_room", &Schema::Unit),
        case("minecraft:multiface_growth", &MULTIFACE_GROWTH),
        case(
            "minecraft:netherrack_replace_blobs",
            &Schema::Record(&[required("target", &BLOCK_STATE), required("state", &BLOCK_STATE), required("radius", &int_provider!(0, 12))]),
        ),
        case("minecraft:no_op", &Schema::Unit),
        case("minecraft:ore", &ORE),
        case("minecraft:overlay", &FEATURES),
        case(
            "minecraft:projected_random_patchy_square",
            &Schema::Record(&[
                required("block", &BLOCK_STATE_PROVIDER),
                required("project_through", &BLOCK_PREDICATE),
                required("size", &int_provider!(1, 16)),
                required("max_projection_height", &crate::schema::NON_NEGATIVE_INT),
            ]),
        ),
        case("minecraft:random_boolean_selector", &Schema::Record(&[required("feature_true", &PLACED_FEATURE), required("feature_false", &PLACED_FEATURE)])),
        case("minecraft:random_neighbor_spread", &NEIGHBOR_SPREAD),
        case("minecraft:random_selector", &RANDOM_SELECTOR),
        case("minecraft:replace_single_block", &REPLACE_SINGLE_BLOCK),
        case("minecraft:root_system", &ROOT_SYSTEM),
        case("minecraft:scattered_ore", &ORE),
        case(
            "minecraft:sculk_patch",
            &Schema::Record(&[
                required("charge_count", &codec_int_range(1, 32)),
                required("amount_per_charge", &codec_int_range(1, 500)),
                required("spread_attempts", &codec_int_range(1, 64)),
                required("growth_rounds", &codec_int_range(0, 8)),
                required("spread_rounds", &codec_int_range(0, 8)),
            ]),
        ),
        case("minecraft:sequence", &FEATURES),
        case("minecraft:simple_block", &Schema::Record(&[required("to_place", &BLOCK_STATE_PROVIDER), defaulted("schedule_tick", &Schema::Bool, Preset::Bool(false))])),
        case("minecraft:simple_random_selector", &FEATURES),
        case("minecraft:single_block_pillar", &PILLAR),
        case("minecraft:speleothem", &SPELEOTHEM),
        case("minecraft:speleothem_cluster", &SPELEOTHEM_CLUSTER),
        case(
            "minecraft:spike",
            &Schema::Record(&[required("state", &BLOCK_STATE), required("can_place_on", &BLOCK_PREDICATE), required("can_replace", &BLOCK_PREDICATE)]),
        ),
        case("minecraft:spring_feature", &SPRING),
        case("minecraft:stepped_column_cluster", &STEPPED_COLUMNS),
        case("minecraft:template", &TEMPLATE),
        case("minecraft:tree", &TREE),
        case(
            "minecraft:underwater_magma",
            &Schema::Record(&[
                required("floor_search_range", &codec_int_range(0, 512)),
                required("placement_radius_around_floor", &codec_int_range(0, 64)),
                required("placement_probability_per_valid_position", &CHANCE),
            ]),
        ),
        case("minecraft:vegetation_patch", &VEGETATION_PATCH),
        case("minecraft:vines", &Schema::Unit),
        case("minecraft:void_start_platform", &Schema::Unit),
        case("minecraft:waterlogged_vegetation_patch", &VEGETATION_PATCH),
        case("minecraft:weighted_random_selector", &WEIGHTED_SELECTOR),
    ],
});
