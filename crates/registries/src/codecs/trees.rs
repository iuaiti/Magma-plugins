use super::checked::Checked;
use super::int_providers::{NON_NEGATIVE_INT_PROVIDER, POSITIVE_INT_PROVIDER};
use super::placements::CHANCE;
use crate::schema::{Dispatch, Field, INT, Kinds, POSITIVE_INT, Preset, Schema, case, codec_int_range, defaulted, required};
use crate::value::Value;

const BLOCKS: Schema = Schema::HolderSet("minecraft:block");

const TRUNK_FIELDS: [Field; 3] = [
    required("base_height", &codec_int_range(0, 32)),
    required("height_rand_a", &codec_int_range(0, 24)),
    required("height_rand_b", &codec_int_range(0, 24)),
];
static TRUNK: [Field; 3] = TRUNK_FIELDS;
const ONE: Preset = Preset::Built(|| Value::Case(0, Box::new(Value::Record(vec![Some(Value::Int(1))]))));
static BRANCH_START_FIELDS: [Field; 2] = [required("min_inclusive", &INT), required("max_inclusive", &INT)];

fn branch_start(value: &Value) -> Option<String> {
    let (min, max) = (value.at(0).int(), value.at(1).int());
    if max < min {
        return Some(format!("Max must be at least min, min_inclusive: {min}, max_inclusive: {max}"));
    }
    if max - min < 1 {
        return Some("Need at least 2 blocks variation for the branch starts to fit both branches".to_owned());
    }
    if min < -16 {
        return Some(format!("Value provider too low: -16 [{min}-{max}]"));
    }
    (max > 0).then(|| format!("Value provider too high: 0 [{min}-{max}]"))
}

pub static TRUNK_PLACER: Schema = Schema::Dispatch(Dispatch {
    key: "type",
    kinds: Kinds::Registry("minecraft:worldgen/trunk_placer_type"),
    cases: &[
        case(
            "minecraft:straight_trunk_placer",
            &Schema::Record(&[TRUNK_FIELDS[0], TRUNK_FIELDS[1], TRUNK_FIELDS[2], defaulted("trunk_width", &POSITIVE_INT_PROVIDER, ONE)]),
        ),
        case("minecraft:forking_trunk_placer", &Schema::Record(&TRUNK)),
        case("minecraft:giant_trunk_placer", &Schema::Record(&TRUNK)),
        case("minecraft:mega_jungle_trunk_placer", &Schema::Record(&TRUNK)),
        case("minecraft:dark_oak_trunk_placer", &Schema::Record(&TRUNK)),
        case("minecraft:fancy_trunk_placer", &Schema::Record(&TRUNK)),
        case(
            "minecraft:bending_trunk_placer",
            &Schema::Record(&[
                TRUNK_FIELDS[0],
                TRUNK_FIELDS[1],
                TRUNK_FIELDS[2],
                defaulted("min_height_for_leaves", &POSITIVE_INT, Preset::Int(1)),
                required("bend_length", &int_provider!(1, 64)),
            ]),
        ),
        case(
            "minecraft:upwards_branching_trunk_placer",
            &Schema::Record(&[
                TRUNK_FIELDS[0],
                TRUNK_FIELDS[1],
                TRUNK_FIELDS[2],
                required("extra_branch_steps", &POSITIVE_INT_PROVIDER),
                required("place_branch_per_log_probability", &CHANCE),
                required("extra_branch_length", &NON_NEGATIVE_INT_PROVIDER),
                required("can_grow_through", &BLOCKS),
            ]),
        ),
        case(
            "minecraft:cherry_trunk_placer",
            &Schema::Record(&[
                TRUNK_FIELDS[0],
                TRUNK_FIELDS[1],
                TRUNK_FIELDS[2],
                required("branch_count", &int_provider!(1, 3)),
                required("branch_horizontal_length", &int_provider!(2, 16)),
                required("branch_start_offset_from_top", &Schema::Custom(&Checked { fields: &BRANCH_START_FIELDS, check: branch_start })),
                required("branch_end_offset_from_top", &int_provider!(-16, 16)),
            ]),
        ),
        case(
            "minecraft:poplar_trunk_placer",
            &Schema::Record(&[
                TRUNK_FIELDS[0],
                TRUNK_FIELDS[1],
                TRUNK_FIELDS[2],
                required("trunk_height_above_branches", &int_provider!(0, 8)),
                required("branch_amount", &int_provider!(1, 4)),
            ]),
        ),
    ],
});
