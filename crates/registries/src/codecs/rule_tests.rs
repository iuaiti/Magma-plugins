use super::block_states::BLOCK_STATE;
use super::density_function::AXIS;
use crate::schema::{Dispatch, FLOAT, Field, INT, Kinds, Preset, Schema, by_name, case, defaulted, list, required};

const BLOCK: Schema = by_name("minecraft:block");
static RULES: Schema = Schema::Record(&[required("rules", &list(&RULE_TEST))]);

pub static RULE_TEST: Schema = Schema::Dispatch(Dispatch {
    key: "predicate_type",
    kinds: Kinds::Registry("minecraft:rule_test_type"),
    cases: &[
        case("minecraft:all_of", &RULES),
        case("minecraft:always_true", &Schema::Unit),
        case("minecraft:any_of", &RULES),
        case("minecraft:block_match", &Schema::Record(&[required("block", &BLOCK)])),
        case("minecraft:blockstate_match", &Schema::Record(&[required("block_state", &BLOCK_STATE)])),
        case("minecraft:not", &Schema::Record(&[required("rule", &RULE_TEST)])),
        case("minecraft:tag_match", &Schema::Record(&[required("tag", &Schema::Identifier)])),
        case("minecraft:height_match", &Schema::Record(&[required("min_inclusive", &INT), required("max_inclusive", &INT)])),
        case("minecraft:random_block_match", &Schema::Record(&[required("block", &BLOCK), required("probability", &FLOAT)])),
        case("minecraft:random_blockstate_match", &Schema::Record(&[required("block_state", &BLOCK_STATE), required("probability", &FLOAT)])),
    ],
});

const LINEAR: [Field; 4] = [
    defaulted("min_chance", &FLOAT, Preset::Float(0.0)),
    defaulted("max_chance", &FLOAT, Preset::Float(0.0)),
    defaulted("min_dist", &INT, Preset::Int(0)),
    defaulted("max_dist", &INT, Preset::Int(0)),
];
const AXIS_ALIGNED: [Field; 5] = [LINEAR[0], LINEAR[1], LINEAR[2], LINEAR[3], defaulted("axis", &AXIS, Preset::Str("y"))];

pub static POS_RULE_TEST: Schema = Schema::Dispatch(Dispatch {
    key: "predicate_type",
    kinds: Kinds::Registry("minecraft:pos_rule_test"),
    cases: &[
        case("minecraft:always_true", &Schema::Unit),
        case("minecraft:linear_pos", &Schema::Record(&LINEAR)),
        case("minecraft:axis_aligned_linear_pos", &Schema::Record(&AXIS_ALIGNED)),
    ],
});
