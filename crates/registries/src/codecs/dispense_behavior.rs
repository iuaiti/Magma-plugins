use super::common::SOUND_EVENT;
use super::enchantment_effects::VEC3;
use super::float_providers::FLOAT_PROVIDER;
use crate::schema::{DOUBLE, Dispatch, Kinds, Schema, case, float_range, list, optional, reference, required};

const SPREAD: Schema = float_range(0.0, 128.0);
const TRANSFORMER: Schema = reference("minecraft:block_transformer");
const SOUND: Schema = Schema::Record(&[required("sound", &SOUND_EVENT), required("volume", &FLOAT_PROVIDER), required("pitch", &FLOAT_PROVIDER)]);

static BEHAVIOR: Schema = Schema::Dispatch(Dispatch {
    key: "type",
    kinds: Kinds::Registry("minecraft:dispense_behavior_type"),
    cases: &[
        case("minecraft:brush_armadillo", &Schema::Unit),
        case("minecraft:charge_respawn_anchor", &Schema::Unit),
        case("minecraft:convert_to_mud", &Schema::Unit),
        case("minecraft:drop_item", &Schema::Unit),
        case("minecraft:empty_bucket", &Schema::Unit),
        case("minecraft:equip", &Schema::Unit),
        case("minecraft:equip_chest", &Schema::Unit),
        case("minecraft:equip_sulfur_cube", &Schema::Unit),
        case("minecraft:fill_bottle", &Schema::Unit),
        case("minecraft:fill_bucket", &Schema::Unit),
        case("minecraft:grow_plant", &Schema::Unit),
        case("minecraft:ignite", &Schema::Unit),
        case("minecraft:insert_into_container", &Schema::Unit),
        case("minecraft:place_armor_stand", &Schema::Unit),
        case("minecraft:place_boat", &Schema::Unit),
        case("minecraft:place_minecart", &Schema::Unit),
        case("minecraft:place_block", &Schema::Unit),
        case("minecraft:shear", &Schema::Unit),
        case(
            "minecraft:shoot_projectile",
            &Schema::Record(&[
                required("offset", &VEC3),
                required("scale", &DOUBLE),
                required("uncertainty", &SPREAD),
                required("power", &SPREAD),
                optional("sound", &SOUND),
            ]),
        ),
        case("minecraft:spawn_golem_from_carved_pumpkin", &Schema::Unit),
        case("minecraft:spawn_mob", &Schema::Unit),
        case("minecraft:spawn_tnt", &Schema::Unit),
        case("minecraft:spawn_wither_from_wither_skeleton_skull", &Schema::Unit),
        case("minecraft:transform_block", &Schema::Record(&[required("transformer", &TRANSFORMER)])),
    ],
});

pub const DISPENSE_BEHAVIOR: Schema = list(&BEHAVIOR);
