use super::shared::{
    BOOL, CONSUME_EFFECTS, DOUBLE, EQUIPMENT_SLOT, FIXED_INT, FLOAT, IDENTIFIER, INT, MOB_EFFECTS,
    NON_NEGATIVE_FLOAT, NON_NEGATIVE_INT, POSITIVE_FLOAT, POSITIVE_INT, SOUND_EVENT, STRING,
    TEMPLATE, UNIT_FLOAT, holder_set,
};
use crate::schema::{
    Check, EnumWire, Preset, Schema, checked_float, defaulted, float_range, lenient_defaulted, list, list_up_to, optional,
    reference, required,
};
use crate::value::Value;

pub static TOOL: Schema = Schema::Record(&[
    required(
        "rules",
        &list(&Schema::Record(&[
            required("blocks", &holder_set("minecraft:block")),
            optional("speed", &POSITIVE_FLOAT),
            optional("correct_for_drops", &BOOL),
        ])),
    ),
    defaulted("default_mining_speed", &FLOAT, Preset::Float(1.0)),
    defaulted("damage_per_block", &NON_NEGATIVE_INT, Preset::Int(1)),
    defaulted("can_destroy_blocks_in_creative", &BOOL, Preset::Bool(true)),
]);

pub static WEAPON: Schema = Schema::Record(&[
    defaulted("item_damage_per_attack", &NON_NEGATIVE_INT, Preset::Int(1)),
    defaulted("disable_blocking_for_seconds", &NON_NEGATIVE_FLOAT, Preset::Float(0.0)),
]);

static REACH: Schema = float_range(0.0, 64.0);

pub static ATTACK_RANGE: Schema = Schema::Record(&[
    defaulted("min_reach", &REACH, Preset::Float(0.0)),
    defaulted("max_reach", &REACH, Preset::Float(3.0)),
    defaulted("min_creative_reach", &REACH, Preset::Float(0.0)),
    defaulted("max_creative_reach", &REACH, Preset::Float(5.0)),
    defaulted("hitbox_margin", &UNIT_FLOAT, Preset::Float(0.3)),
    defaulted("mob_factor", &checked_float(0.0, 2.0, false, Check::Outside), Preset::Float(1.0)),
]);

pub static ENCHANTABLE: Schema = Schema::Record(&[required("value", &POSITIVE_INT)]);

pub static EQUIPPABLE: Schema = Schema::Record(&[
    required("slot", &EQUIPMENT_SLOT),
    optional("equip_sound", &SOUND_EVENT),
    optional("asset_id", &IDENTIFIER),
    optional("camera_overlay", &IDENTIFIER),
    optional("allowed_entities", &holder_set("minecraft:entity_type")),
    defaulted("dispensable", &BOOL, Preset::Bool(true)),
    defaulted("swappable", &BOOL, Preset::Bool(true)),
    defaulted("damage_on_hurt", &BOOL, Preset::Bool(true)),
    defaulted("equip_on_interact", &BOOL, Preset::Bool(false)),
    defaulted("can_be_sheared", &BOOL, Preset::Bool(false)),
    optional("shearing_sound", &SOUND_EVENT),
]);

pub static REPAIRABLE: Schema = Schema::Record(&[required("items", &holder_set("minecraft:item"))]);

pub static DEATH_PROTECTION: Schema =
    Schema::Record(&[defaulted("death_effects", &CONSUME_EFFECTS, Preset::EmptyList)]);

static DAMAGE_TYPES: Schema = holder_set("minecraft:damage_type");

pub static BLOCKS_ATTACKS: Schema = Schema::Record(&[
    defaulted("block_delay_seconds", &NON_NEGATIVE_FLOAT, Preset::Float(0.0)),
    defaulted("disable_cooldown_scale", &NON_NEGATIVE_FLOAT, Preset::Float(1.0)),
    defaulted(
        "damage_reductions",
        &list(&Schema::Record(&[
            defaulted("horizontal_blocking_angle", &POSITIVE_FLOAT, Preset::Float(90.0)),
            optional("type", &DAMAGE_TYPES),
            required("base", &FLOAT),
            required("factor", &FLOAT),
        ])),
        Preset::Built(default_reductions),
    ),
    defaulted(
        "item_damage",
        &Schema::Record(&[
            required("threshold", &NON_NEGATIVE_FLOAT),
            required("base", &FLOAT),
            required("factor", &FLOAT),
        ]),
        Preset::Built(default_item_damage),
    ),
    optional("bypassed_by", &DAMAGE_TYPES),
    optional("block_sound", &SOUND_EVENT),
    optional("disabled_sound", &SOUND_EVENT),
]);

fn default_reductions() -> Value {
    Value::List(vec![Value::Record(vec![
        Value::Float(90.0),
        Value::Absent,
        Value::Float(0.0),
        Value::Float(1.0),
    ])])
}

fn default_item_damage() -> Value {
    Value::Record(vec![Value::Float(1.0), Value::Float(0.0), Value::Float(1.0)])
}

pub static PIERCING_WEAPON: Schema = Schema::Record(&[
    defaulted("deals_knockback", &BOOL, Preset::Bool(true)),
    defaulted("dismounts", &BOOL, Preset::Bool(false)),
    optional("sound", &SOUND_EVENT),
    optional("hit_sound", &SOUND_EVENT),
]);

static CONDITION: Schema = Schema::Record(&[
    required("max_duration_ticks", &NON_NEGATIVE_INT),
    defaulted("min_speed", &FLOAT, Preset::Float(0.0)),
    defaulted("min_relative_speed", &FLOAT, Preset::Float(0.0)),
]);

pub static KINETIC_WEAPON: Schema = Schema::Record(&[
    defaulted("contact_cooldown_ticks", &NON_NEGATIVE_INT, Preset::Int(10)),
    defaulted("delay_ticks", &NON_NEGATIVE_INT, Preset::Int(0)),
    optional("dismount_conditions", &CONDITION),
    optional("knockback_conditions", &CONDITION),
    optional("damage_conditions", &CONDITION),
    defaulted("forward_movement", &FLOAT, Preset::Float(0.0)),
    defaulted("damage_multiplier", &FLOAT, Preset::Float(1.0)),
    optional("sound", &SOUND_EVENT),
    optional("hit_sound", &SOUND_EVENT),
]);

pub static SWING_ANIMATION: Schema = Schema::Record(&[
    defaulted(
        "type",
        &Schema::Enum(&[("none", 0), ("whack", 1), ("stab", 2)], EnumWire::Zero),
        Preset::Enum(1),
    ),
    defaulted("duration", &NON_NEGATIVE_INT, Preset::Int(6)),
]);

pub static BLOCK_TRANSFORMER: Schema = reference("minecraft:block_transformer");

pub static VILLAGER_FOOD: Schema = Schema::Record(&[required("nutrition", &POSITIVE_INT)]);

pub static MAP_DECORATIONS: Schema = Schema::Map {
    key: &STRING,
    value: &Schema::Record(&[
        required("type", &reference("minecraft:map_decoration_type")),
        required("x", &DOUBLE),
        required("z", &DOUBLE),
        required("rotation", &FLOAT),
    ]),
};

pub static MAP_POST_PROCESSING: Schema = Schema::Enum(&[("lock", 0), ("scale", 1)], EnumWire::Zero);

pub static CHARGED_PROJECTILES: Schema = list_up_to(&TEMPLATE, 1024);

static POTION: Schema = reference("minecraft:potion");

pub static POTION_CONTENTS: Schema = Schema::Either {
    first: &Schema::Record(&[
        optional("potion", &POTION),
        optional("custom_color", &FIXED_INT),
        defaulted("custom_effects", &MOB_EFFECTS, Preset::EmptyList),
        optional("custom_name", &STRING),
    ]),
    second: &Schema::Lift {
        inner: &POTION,
        into: bare_potion,
    },
    tagged: false,
};

fn bare_potion(potion: Value) -> Result<Value, String> {
    Ok(Value::Record(vec![
        potion,
        Value::Absent,
        Value::List(Vec::new()),
        Value::Absent,
    ]))
}

pub static SUSPICIOUS_STEW_EFFECTS: Schema = list(&Schema::Record(&[
    required("id", &reference("minecraft:mob_effect")),
    lenient_defaulted("duration", &INT, Preset::Int(160)),
]));
