use super::common::SOUND_EVENT;
use super::enchantment_effects::{ATTRIBUTE, ENTITY_EFFECT, LOCATION_EFFECT};
use super::keyed::Keyed;
use super::loot_conditions::LOOT_CONDITION;
use super::loot_validation::{ConditionalList, ENCHANTED_DAMAGE, ENCHANTED_ENTITY, ENCHANTED_ITEM, ENCHANTED_LOCATION, HIT_BLOCK};
use super::value_effects::VALUE_EFFECT;
use crate::schema::{Case, INT, NON_NEGATIVE_INT, Preset, Schema, case, defaulted, inline, int_range, list, optional, required};
use crate::value::Value;

static TARGETS: Schema = Schema::Enum(&["attacker", "damaging_entity", "victim"]);
static NON_DAMAGE_TARGETS: Schema = Schema::Enum(&["attacker", "victim"]);
const REQUIREMENTS: crate::schema::Field = optional("requirements", &LOOT_CONDITION);

static CONDITIONAL_VALUE: Schema = Schema::Record(&[required("effect", &VALUE_EFFECT), REQUIREMENTS]);
static CONDITIONAL_ENTITY: Schema = Schema::Record(&[required("effect", &ENTITY_EFFECT), REQUIREMENTS]);
static CONDITIONAL_LOCATION: Schema = Schema::Record(&[required("effect", &LOCATION_EFFECT), REQUIREMENTS]);
static CONDITIONAL_IMMUNITY: Schema = Schema::Record(&[required("effect", &Schema::Unit), REQUIREMENTS]);
static TARGETED_ENTITY: Schema = Schema::Record(&[required("enchanted", &TARGETS), required("affected", &TARGETS), required("effect", &ENTITY_EFFECT), REQUIREMENTS]);
static EQUIPMENT_DROP: Schema = Schema::Record(&[required("enchanted", &NON_DAMAGE_TARGETS), required("effect", &VALUE_EFFECT), REQUIREMENTS]);
static VALUES: Schema = list(&CONDITIONAL_VALUE);
static ENTITIES: Schema = list(&CONDITIONAL_ENTITY);
static LOCATIONS: Schema = list(&CONDITIONAL_LOCATION);
static IMMUNITIES: Schema = list(&CONDITIONAL_IMMUNITY);
static TARGETED: Schema = list(&TARGETED_ENTITY);
static EQUIPMENT_DROPS: Schema = list(&EQUIPMENT_DROP);

static DAMAGE_VALUES: Schema = Schema::Custom(&ConditionalList { inner: &VALUES, element: &CONDITIONAL_VALUE, allowed: ENCHANTED_DAMAGE });
static ITEM_VALUES: Schema = Schema::Custom(&ConditionalList { inner: &VALUES, element: &CONDITIONAL_VALUE, allowed: ENCHANTED_ITEM });
static ENTITY_VALUES: Schema = Schema::Custom(&ConditionalList { inner: &VALUES, element: &CONDITIONAL_VALUE, allowed: ENCHANTED_ENTITY });
static DAMAGE_IMMUNITIES: Schema = Schema::Custom(&ConditionalList { inner: &IMMUNITIES, element: &CONDITIONAL_IMMUNITY, allowed: ENCHANTED_DAMAGE });
static DAMAGE_TARGETED: Schema = Schema::Custom(&ConditionalList { inner: &TARGETED, element: &TARGETED_ENTITY, allowed: ENCHANTED_DAMAGE });
static DAMAGE_ENTITIES: Schema = Schema::Custom(&ConditionalList { inner: &ENTITIES, element: &CONDITIONAL_ENTITY, allowed: ENCHANTED_DAMAGE });
static BLOCK_ENTITIES: Schema = Schema::Custom(&ConditionalList { inner: &ENTITIES, element: &CONDITIONAL_ENTITY, allowed: HIT_BLOCK });
static ENTITY_ENTITIES: Schema = Schema::Custom(&ConditionalList { inner: &ENTITIES, element: &CONDITIONAL_ENTITY, allowed: ENCHANTED_ENTITY });
static DAMAGE_DROPS: Schema = Schema::Custom(&ConditionalList { inner: &EQUIPMENT_DROPS, element: &EQUIPMENT_DROP, allowed: ENCHANTED_DAMAGE });
pub static PLACED_LOCATIONS: Schema = Schema::Custom(&ConditionalList { inner: &LOCATIONS, element: &CONDITIONAL_LOCATION, allowed: ENCHANTED_LOCATION });
static ATTRIBUTES: Schema = list(&ATTRIBUTE);
static CHARGING_SOUND: Schema = Schema::Record(&[optional("start", &SOUND_EVENT), optional("mid", &SOUND_EVENT), optional("end", &SOUND_EVENT)]);
static CHARGING_SOUNDS: Schema = list(&CHARGING_SOUND);
static SOUNDS: Schema = list(&SOUND_EVENT);

pub static EFFECT_COMPONENTS: [Case; 31] = [
    case("minecraft:damage_protection", &DAMAGE_VALUES),
    case("minecraft:damage_immunity", &DAMAGE_IMMUNITIES),
    case("minecraft:damage", &DAMAGE_VALUES),
    case("minecraft:smash_damage_per_fallen_block", &DAMAGE_VALUES),
    case("minecraft:knockback", &DAMAGE_VALUES),
    case("minecraft:armor_effectiveness", &DAMAGE_VALUES),
    case("minecraft:post_attack", &DAMAGE_TARGETED),
    case("minecraft:post_piercing_attack", &DAMAGE_ENTITIES),
    case("minecraft:hit_block", &BLOCK_ENTITIES),
    case("minecraft:item_damage", &ITEM_VALUES),
    case("minecraft:equipment_drops", &DAMAGE_DROPS),
    case("minecraft:location_changed", &PLACED_LOCATIONS),
    case("minecraft:tick", &ENTITY_ENTITIES),
    case("minecraft:ammo_use", &ITEM_VALUES),
    case("minecraft:projectile_piercing", &ITEM_VALUES),
    case("minecraft:projectile_spawned", &ENTITY_ENTITIES),
    case("minecraft:projectile_spread", &ENTITY_VALUES),
    case("minecraft:projectile_count", &ENTITY_VALUES),
    case("minecraft:trident_return_acceleration", &ENTITY_VALUES),
    case("minecraft:fishing_time_reduction", &ENTITY_VALUES),
    case("minecraft:fishing_luck_bonus", &ENTITY_VALUES),
    case("minecraft:block_experience", &ITEM_VALUES),
    case("minecraft:mob_experience", &ENTITY_VALUES),
    case("minecraft:repair_with_xp", &ITEM_VALUES),
    case("minecraft:attributes", &ATTRIBUTES),
    case("minecraft:crossbow_charge_time", &VALUE_EFFECT),
    case("minecraft:crossbow_charging_sounds", &CHARGING_SOUNDS),
    case("minecraft:trident_sound", &SOUNDS),
    case("minecraft:prevent_equipment_drop", &Schema::Unit),
    case("minecraft:prevent_armor_change", &Schema::Unit),
    case("minecraft:trident_spin_attack_strength", &VALUE_EFFECT),
];

static EFFECTS: Schema = Schema::Custom(&Keyed { registry: "minecraft:enchantment_effect_component_type", cases: &EFFECT_COMPONENTS });
static COST: Schema = Schema::Record(&[required("base", &INT), required("per_level_above_first", &INT)]);
pub static SLOT_GROUPS: Schema = Schema::Enum(&["any", "mainhand", "offhand", "hand", "feet", "legs", "chest", "head", "armor", "body", "saddle"]);
static SLOTS: Schema = list(&SLOT_GROUPS);
static WEIGHT: Schema = int_range(1, 1024);
static MAX_LEVEL: Schema = int_range(1, 255);
static ITEMS: Schema = Schema::HolderSet("minecraft:item");
static DEFINITION: Schema = Schema::Record(&[
    required("supported_items", &ITEMS),
    optional("primary_items", &ITEMS),
    required("weight", &WEIGHT),
    required("max_level", &MAX_LEVEL),
    required("min_cost", &COST),
    required("max_cost", &COST),
    required("anvil_cost", &NON_NEGATIVE_INT),
    required("slots", &SLOTS),
]);
const NO_ENCHANTMENTS: Preset = Preset::Built(|| Value::Direct(Vec::new()));
const NO_EFFECTS: Preset = Preset::Built(|| Value::Map(Vec::new()));

pub static ENCHANTMENT: Schema = Schema::Record(&[
    required("description", &Schema::Text),
    inline(&DEFINITION),
    defaulted("exclusive_set", &Schema::HolderSet("minecraft:enchantment"), NO_ENCHANTMENTS),
    defaulted("effects", &EFFECTS, NO_EFFECTS),
]);
