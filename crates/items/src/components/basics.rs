use super::shared::{
    BOOL, CONSUME_EFFECTS, DOUBLE, FLOAT, IDENTIFIER, NO_FIELDS, NON_NEGATIVE_FLOAT,
    NON_NEGATIVE_INT, OUTSIDE_UNIT_FLOAT, POSITIVE_FLOAT, RGB, SOUND_EVENT, STRING, TEXT, holder_set,
};
use crate::schema::{
    Bounds, Case, Check, DispatchKey, EnumWire, ListShape, Preset, Schema, checked_int, defaulted, list,
    optional, reference, required,
};
use crate::value::Value;

pub static USE_EFFECTS: Schema = Schema::Record(&[
    defaulted("can_sprint", &BOOL, Preset::Bool(false)),
    defaulted("interact_vibrations", &BOOL, Preset::Bool(true)),
    defaulted("speed_multiplier", &OUTSIDE_UNIT_FLOAT, Preset::Float(0.2)),
]);

pub static DAMAGE_TYPE: Schema = reference("minecraft:damage_type");

pub static RARITY: Schema = Schema::Enum(&[("common", 0), ("uncommon", 1), ("rare", 2), ("epic", 3)], EnumWire::Zero);

pub static ENCHANTMENTS: Schema = Schema::Map {
    key: &reference("minecraft:enchantment"),
    value: &checked_int(1, 255, Check::Outside),
};

pub static ATTRIBUTE_MODIFIERS: Schema = list(&Schema::Record(&[
    required("type", &reference("minecraft:attribute")),
    required("id", &IDENTIFIER),
    required("amount", &DOUBLE),
    required(
        "operation",
        &Schema::Enum(&[
            ("add_value", 0),
            ("add_multiplied_base", 1),
            ("add_multiplied_total", 2),
        ], EnumWire::Zero),
    ),
    defaulted(
        "slot",
        &Schema::Enum(&[
            ("any", 0),
            ("mainhand", 1),
            ("offhand", 2),
            ("hand", 3),
            ("feet", 4),
            ("legs", 5),
            ("chest", 6),
            ("head", 7),
            ("armor", 8),
            ("body", 9),
            ("saddle", 10),
        ], EnumWire::Zero),
        Preset::Enum(0),
    ),
    defaulted(
        "display",
        &Schema::Dispatch {
            key: "type",
            by: DispatchKey::Name,
            cases: &[
                Case {
                    name: "default",
                    wire: 0,
                    body: &NO_FIELDS,
                },
                Case {
                    name: "hidden",
                    wire: 1,
                    body: &NO_FIELDS,
                },
                Case {
                    name: "override",
                    wire: 2,
                    body: &Schema::Record(&[required("value", &TEXT)]),
                },
            ],
        },
        Preset::Built(default_display),
    ),
]));

fn default_display() -> Value {
    Value::Choice(0, Box::new(Value::Record(Vec::new())))
}

pub static CUSTOM_MODEL_DATA: Schema = Schema::Record(&[
    defaulted("floats", &list(&FLOAT), Preset::EmptyList),
    defaulted("flags", &list(&BOOL), Preset::EmptyList),
    defaulted("strings", &list(&STRING), Preset::EmptyList),
    defaulted("colors", &list(&RGB), Preset::EmptyList),
]);

pub static TOOLTIP_DISPLAY: Schema = Schema::Record(&[
    defaulted("split_lines", &BOOL, Preset::Bool(true)),
    defaulted("hide_tooltip", &BOOL, Preset::Bool(false)),
    defaulted(
        "hidden_components",
        &Schema::List(ListShape {
            element: &reference("minecraft:data_component_type"),
            min: 0,
            max: usize::MAX,
            bounds: Bounds::Range,
            distinct: true,
            counted: true,
        }),
        Preset::EmptyList,
    ),
]);

pub static FOOD: Schema = Schema::Record(&[
    required("nutrition", &NON_NEGATIVE_INT),
    required("saturation", &FLOAT),
    defaulted("can_always_eat", &BOOL, Preset::Bool(false)),
]);

pub static CONSUMABLE: Schema = Schema::Record(&[
    defaulted("consume_seconds", &NON_NEGATIVE_FLOAT, Preset::Float(1.6)),
    defaulted(
        "animation",
        &Schema::Enum(&[
            ("none", 0),
            ("eat", 1),
            ("drink", 2),
            ("block", 3),
            ("bow", 4),
            ("trident", 5),
            ("crossbow", 6),
            ("spyglass", 7),
            ("toot_horn", 8),
            ("brush", 9),
            ("bundle", 10),
            ("spear", 11),
        ], EnumWire::Zero),
        Preset::Enum(1),
    ),
    optional("sound", &SOUND_EVENT),
    defaulted("has_consume_particles", &BOOL, Preset::Bool(true)),
    defaulted("on_consume_effects", &CONSUME_EFFECTS, Preset::EmptyList),
]);

pub static USE_COOLDOWN: Schema = Schema::Record(&[
    required("seconds", &POSITIVE_FLOAT),
    optional("cooldown_group", &IDENTIFIER),
]);

pub static DAMAGE_RESISTANT: Schema =
    Schema::Record(&[required("types", &holder_set("minecraft:damage_type"))]);
