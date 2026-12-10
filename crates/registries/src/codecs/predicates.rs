use super::bounds::{DOUBLE_BOUNDS, INT_BOUNDS};
use super::component_predicates::PARTIAL_COMPONENTS;
use super::components::{EXACT_COMPONENTS, NBT_PREDICATE, SLOT_RANGE};
use super::keyed::Keyed;
use crate::schema::{
    Dispatch, Field, Kinds, POSITIVE_INT, Preset, Schema, by_name, case, defaulted, inline, list, optional, required,
};
use crate::value::Value;

const ANY: Preset = Preset::Built(|| Value::Record(vec![None, None]));
const EMPTY_MAP: Preset = Preset::Built(|| Value::Map(Vec::new()));
const ANY_FOOD: Preset = Preset::Built(|| Value::Record(vec![Some(Value::Record(vec![None, None])), Some(Value::Record(vec![None, None]))]));
const GAME_TYPES: [&str; 4] = ["survival", "creative", "adventure", "spectator"];
const ANY_GAME_TYPE: Preset = Preset::Built(|| Value::List(GAME_TYPES.iter().map(|name| Value::String((*name).to_owned())).collect()));

const fn ints(name: &'static str) -> Field {
    defaulted(name, &INT_BOUNDS, ANY)
}

const fn doubles(name: &'static str) -> Field {
    defaulted(name, &DOUBLE_BOUNDS, ANY)
}

const fn flag(name: &'static str) -> Field {
    optional(name, &Schema::Bool)
}

static POSITION: Schema = Schema::Record(&[doubles("x"), doubles("y"), doubles("z")]);
static LIGHT: Schema = Schema::Record(&[ints("light")]);
static RANGED_MATCHER: Schema = Schema::Record(&[optional("min", &Schema::String), optional("max", &Schema::String)]);
static VALUE_MATCHER: Schema = Schema::Either(&Schema::String, &RANGED_MATCHER);
pub static STATE_PROPERTIES: Schema = Schema::Map(&Schema::String, &VALUE_MATCHER);
static FLUID: Schema = Schema::Record(&[optional("fluids", &Schema::HolderSet("minecraft:fluid")), optional("state", &STATE_PROPERTIES)]);
static COMPONENT_MATCHERS: Schema = Schema::Record(&[defaulted("components", &EXACT_COMPONENTS, EMPTY_MAP), defaulted("predicates", &PARTIAL_COMPONENTS, EMPTY_MAP)]);

pub static BLOCK: Schema = Schema::Record(&[
    optional("blocks", &Schema::HolderSet("minecraft:block")),
    optional("state", &STATE_PROPERTIES),
    optional("nbt", &NBT_PREDICATE),
    inline(&COMPONENT_MATCHERS),
]);

pub static LOCATION: Schema = Schema::Record(&[
    optional("position", &POSITION),
    optional("biomes", &Schema::HolderSet("minecraft:worldgen/biome")),
    optional("structures", &Schema::HolderSet("minecraft:worldgen/structure")),
    optional("dimension", &Schema::Identifier),
    flag("smokey"),
    optional("light", &LIGHT),
    optional("block", &BLOCK),
    optional("fluid", &FLUID),
    flag("can_see_sky"),
]);

pub static ITEM: Schema = Schema::Record(&[optional("items", &Schema::HolderSet("minecraft:item")), ints("count"), inline(&COMPONENT_MATCHERS)]);

static DISTANCE: Schema = Schema::Record(&[doubles("x"), doubles("y"), doubles("z"), doubles("horizontal"), doubles("absolute")]);
static MOVEMENT: Schema = Schema::Record(&[
    doubles("x"),
    doubles("y"),
    doubles("z"),
    doubles("speed"),
    doubles("horizontal_speed"),
    doubles("vertical_speed"),
    doubles("fall_distance"),
]);
static EFFECT_INSTANCE: Schema = Schema::Record(&[ints("amplifier"), ints("duration"), flag("ambient"), flag("visible")]);
pub static EFFECTS: Schema = Schema::Map(&by_name("minecraft:mob_effect"), &EFFECT_INSTANCE);
static FLAGS: Schema = Schema::Record(&[
    flag("is_on_ground"),
    flag("is_on_fire"),
    flag("is_sneaking"),
    flag("is_sprinting"),
    flag("is_swimming"),
    flag("is_flying"),
    flag("is_baby"),
    flag("is_in_water"),
    flag("is_fall_flying"),
]);
static EQUIPMENT: Schema = Schema::Record(&[
    optional("head", &ITEM),
    optional("chest", &ITEM),
    optional("legs", &ITEM),
    optional("feet", &ITEM),
    optional("body", &ITEM),
    optional("saddle", &ITEM),
    optional("mainhand", &ITEM),
    optional("offhand", &ITEM),
]);
static SLOTS: Schema = Schema::Map(&SLOT_RANGE, &ITEM);
static STRINGS: Schema = list(&Schema::String);
static ENTITY_TAGS: Schema = Schema::Record(&[optional("any_of", &STRINGS), optional("all_of", &STRINGS), optional("none_of", &STRINGS)]);
static LIGHTNING: Schema = Schema::Record(&[ints("blocks_set_on_fire"), optional("entity_struck", &ENTITY)]);
static FOOD: Schema = Schema::Record(&[ints("level"), doubles("saturation")]);
static GAME_TYPE: Schema = Schema::Enum(&GAME_TYPES);
static GAME_TYPE_LIST: Schema = list(&GAME_TYPE);
static CUSTOM_STAT: Schema = Schema::Record(&[required("stat", &by_name("minecraft:custom_stat")), ints("value")]);
static BLOCK_STAT: Schema = Schema::Record(&[required("stat", &by_name("minecraft:block")), ints("value")]);
static ITEM_STAT: Schema = Schema::Record(&[required("stat", &by_name("minecraft:item")), ints("value")]);
static ENTITY_STAT: Schema = Schema::Record(&[required("stat", &by_name("minecraft:entity_type")), ints("value")]);
static STAT: Schema = Schema::Dispatch(Dispatch {
    key: "type",
    kinds: Kinds::Registry("minecraft:stat_type"),
    cases: &[
        case("minecraft:mined", &BLOCK_STAT),
        case("minecraft:crafted", &ITEM_STAT),
        case("minecraft:used", &ITEM_STAT),
        case("minecraft:broken", &ITEM_STAT),
        case("minecraft:picked_up", &ITEM_STAT),
        case("minecraft:dropped", &ITEM_STAT),
        case("minecraft:killed", &ENTITY_STAT),
        case("minecraft:killed_by", &ENTITY_STAT),
        case("minecraft:custom", &CUSTOM_STAT),
    ],
});
static STATS: Schema = list(&STAT);
static RECIPES: Schema = Schema::Map(&Schema::Identifier, &Schema::Bool);
static CRITERIA: Schema = Schema::Map(&Schema::String, &Schema::Bool);
static ADVANCEMENT: Schema = Schema::Either(&Schema::Bool, &CRITERIA);
static ADVANCEMENTS: Schema = Schema::Map(&Schema::Identifier, &ADVANCEMENT);
static INPUT: Schema = Schema::Record(&[flag("forward"), flag("backward"), flag("left"), flag("right"), flag("jump"), flag("sneak"), flag("sprint")]);
static PLAYER: Schema = Schema::Record(&[
    ints("level"),
    defaulted("food", &FOOD, ANY_FOOD),
    defaulted("gamemode", &GAME_TYPE_LIST, ANY_GAME_TYPE),
    defaulted("stats", &STATS, Preset::EmptyList),
    defaulted("recipes", &RECIPES, EMPTY_MAP),
    defaulted("advancements", &ADVANCEMENTS, EMPTY_MAP),
    optional("looking_at", &ENTITY),
    optional("input", &INPUT),
]);
static RAIDER: Schema = Schema::Record(&[defaulted("has_raid", &Schema::Bool, Preset::Bool(false)), defaulted("is_captain", &Schema::Bool, Preset::Bool(false))]);

pub static ENTITY_PARTS: [crate::schema::Case; 25] = [
    case("minecraft:entity_type", &Schema::HolderSet("minecraft:entity_type")),
    case("minecraft:location", &LOCATION),
    case("minecraft:stepping_on", &LOCATION),
    case("minecraft:movement_affected_by", &LOCATION),
    case("minecraft:distance", &DISTANCE),
    case("minecraft:movement", &MOVEMENT),
    case("minecraft:effects", &EFFECTS),
    case("minecraft:nbt", &NBT_PREDICATE),
    case("minecraft:flags", &FLAGS),
    case("minecraft:equipment", &EQUIPMENT),
    case("minecraft:periodic_tick", &POSITIVE_INT),
    case("minecraft:vehicle", &ENTITY),
    case("minecraft:passenger", &ENTITY),
    case("minecraft:targeted_entity", &ENTITY),
    case("minecraft:team", &Schema::String),
    case("minecraft:slots", &SLOTS),
    case("minecraft:components", &EXACT_COMPONENTS),
    case("minecraft:predicates", &PARTIAL_COMPONENTS),
    case("minecraft:entity_tags", &ENTITY_TAGS),
    case("minecraft:type_specific/lightning", &LIGHTNING),
    case("minecraft:type_specific/fishing_hook", &Schema::Record(&[flag("in_open_water")])),
    case("minecraft:type_specific/player", &PLAYER),
    case("minecraft:type_specific/cube_mob", &Schema::Record(&[ints("size")])),
    case("minecraft:type_specific/raider", &RAIDER),
    case("minecraft:type_specific/sheep", &Schema::Record(&[flag("sheared")])),
];

pub static ENTITY: Schema = Schema::Custom(&Keyed { registry: "minecraft:entity_sub_predicate_type", cases: &ENTITY_PARTS });

static TAG_PREDICATE: Schema = Schema::Record(&[required("id", &Schema::HolderSet("minecraft:damage_type")), required("expected", &Schema::Bool)]);
static TAG_PREDICATES: Schema = list(&TAG_PREDICATE);

pub static DAMAGE_SOURCE: Schema = Schema::Record(&[
    defaulted("tags", &TAG_PREDICATES, Preset::EmptyList),
    optional("direct_entity", &ENTITY),
    optional("source_entity", &ENTITY),
    flag("is_direct"),
]);
