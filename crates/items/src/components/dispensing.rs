use calcite_java::float_to_string;

use super::equipment::BLOCK_TRANSFORMER;
use super::shared::{DOUBLE, FLOAT, NO_FIELDS, SOUND_EVENT};
use crate::particles::VEC3;
use crate::schema::{Case, DispatchKey, Schema, float_range, list, optional, required};
use crate::value::Value;

const UNIFORM: u16 = 1;
const CLAMPED_NORMAL: u16 = 2;
const TRAPEZOID: u16 = 3;

static SPREAD: Schema = float_range(0.0, 128.0);

static DISPATCHED_FLOAT: Schema = Schema::Dispatch {
    key: "type",
    by: DispatchKey::Registry("minecraft:float_provider_type"),
    cases: &[
        Case { name: "minecraft:constant", wire: 0, body: &Schema::Record(&[required("value", &FLOAT)]) },
        Case {
            name: "minecraft:uniform",
            wire: 1,
            body: &Schema::Record(&[required("min_inclusive", &FLOAT), required("max_exclusive", &FLOAT)]),
        },
        Case {
            name: "minecraft:clamped_normal",
            wire: 2,
            body: &Schema::Record(&[required("mean", &FLOAT), required("deviation", &FLOAT), required("min", &FLOAT), required("max", &FLOAT)]),
        },
        Case {
            name: "minecraft:trapezoid",
            wire: 3,
            body: &Schema::Record(&[required("min", &FLOAT), required("max", &FLOAT), required("plateau", &FLOAT)]),
        },
    ],
};

static FLOAT_PROVIDER: Schema = Schema::Either {
    first: &FLOAT,
    second: &Schema::Checked { inner: &DISPATCHED_FLOAT, check: valid_float_provider },
    tagged: false,
};

fn valid_float_provider(value: &Value) -> Result<(), String> {
    let Value::Choice(kind, body) = value else {
        return Ok(());
    };
    let Value::Record(fields) = body.as_ref() else {
        return Ok(());
    };
    let float = |index: usize| match fields.get(index) {
        Some(Value::Float(value)) => *value,
        _ => 0.0,
    };
    let shown = |index: usize| float_to_string(float(index));
    match *kind {
        UNIFORM if float(1) <= float(0) => Err(format!("Max must be larger than min, min: {}, max: {}", shown(0), shown(1))),
        CLAMPED_NORMAL if float(3) < float(2) => Err(format!("Max must be larger than min: [{}, {}]", shown(2), shown(3))),
        TRAPEZOID if float(1) < float(0) => Err(format!("Max must be larger than min: [{}, {}]", shown(0), shown(1))),
        TRAPEZOID if float(2) > float(1) - float(0) => Err(format!("Plateau can at most be the full span: [{}, {}]", shown(0), shown(1))),
        _ => Ok(()),
    }
}

static SOUND: Schema = Schema::Record(&[
    required("sound", &SOUND_EVENT),
    required("volume", &FLOAT_PROVIDER),
    required("pitch", &FLOAT_PROVIDER),
]);

const fn unit(name: &'static str, wire: i32) -> Case {
    Case { name, wire, body: &NO_FIELDS }
}

static BEHAVIOR: Schema = Schema::Dispatch {
    key: "type",
    by: DispatchKey::Registry("minecraft:dispense_behavior_type"),
    cases: &[
        unit("minecraft:brush_armadillo", 0),
        unit("minecraft:charge_respawn_anchor", 1),
        unit("minecraft:convert_to_mud", 2),
        unit("minecraft:drop_item", 3),
        unit("minecraft:empty_bucket", 4),
        unit("minecraft:equip", 5),
        unit("minecraft:equip_chest", 6),
        unit("minecraft:equip_sulfur_cube", 7),
        unit("minecraft:fill_bottle", 8),
        unit("minecraft:fill_bucket", 9),
        unit("minecraft:grow_plant", 10),
        unit("minecraft:ignite", 11),
        unit("minecraft:insert_into_container", 12),
        unit("minecraft:place_armor_stand", 13),
        unit("minecraft:place_boat", 14),
        unit("minecraft:place_minecart", 15),
        unit("minecraft:place_block", 16),
        unit("minecraft:shear", 17),
        Case {
            name: "minecraft:shoot_projectile",
            wire: 18,
            body: &Schema::Record(&[
                required("offset", &VEC3),
                required("scale", &DOUBLE),
                required("uncertainty", &SPREAD),
                required("power", &SPREAD),
                optional("sound", &SOUND),
            ]),
        },
        unit("minecraft:spawn_golem_from_carved_pumpkin", 19),
        unit("minecraft:spawn_mob", 20),
        unit("minecraft:spawn_tnt", 21),
        unit("minecraft:spawn_wither_from_wither_skeleton_skull", 22),
        Case { name: "minecraft:transform_block", wire: 23, body: &Schema::Record(&[required("transformer", &BLOCK_TRANSFORMER)]) },
    ],
};

pub(crate) static BEHAVIOR_LIST: Schema = list(&BEHAVIOR);

pub static DISPENSE_BEHAVIOR: Schema = Schema::Holder { registry: "minecraft:dispense_behavior", inline: &BEHAVIOR_LIST };
