use super::common::SOUND_EVENT;
use super::enchantment::PLACED_LOCATIONS;
use super::float_providers::NON_NEGATIVE_FLOAT_PROVIDER;
use crate::schema::{DOUBLE, FLOAT, NON_NEGATIVE_INT, POSITIVE_INT, Preset, Schema, by_name, defaulted, fixed_reference, inline, list, optional, required};

const OPERATIONS: Schema = Schema::Enum(&["add_value", "add_multiplied_base", "add_multiplied_total"]);
const MODIFIER: Schema = Schema::Record(&[required("id", &Schema::Identifier), required("amount", &DOUBLE), required("operation", &OPERATIONS)]);
const ATTRIBUTE: Schema = by_name("minecraft:attribute");
const ATTRIBUTE_ENTRY: Schema = Schema::Record(&[required("attribute", &ATTRIBUTE), inline(&MODIFIER)]);
const ATTRIBUTE_ENTRIES: Schema = list(&ATTRIBUTE_ENTRY);
const EXPLOSION: Schema = Schema::Record(&[required("power", &NON_NEGATIVE_INT), required("causes_fire", &Schema::Bool), required("fuse", &POSITIVE_INT)]);
const DAMAGE_TYPE: Schema = fixed_reference("minecraft:damage_type");
const CONTACT_DAMAGE: Schema = Schema::Record(&[
    required("damage_type", &DAMAGE_TYPE),
    required("amount", &NON_NEGATIVE_FLOAT_PROVIDER),
    required("attribute_to_source", &Schema::Bool),
]);
const KNOCKBACK: Schema = Schema::Record(&[required("horizontal_power", &FLOAT), required("vertical_power", &FLOAT)]);
const SOUNDS: Schema = Schema::Record(&[
    optional("hit_sound", &SOUND_EVENT),
    optional("push_sound", &SOUND_EVENT),
    required("push_sound_impulse_threshold", &FLOAT),
    required("push_sound_cooldown", &FLOAT),
]);

pub const SULFUR_CUBE_ARCHETYPE: Schema = Schema::Record(&[
    required("items", &Schema::HolderSet("minecraft:item")),
    required("attribute_modifiers", &ATTRIBUTE_ENTRIES),
    defaulted("buoyant", &Schema::Bool, Preset::Bool(false)),
    optional("explosion", &EXPLOSION),
    optional("contact_damage", &CONTACT_DAMAGE),
    required("knockback_modifiers", &KNOCKBACK),
    required("sound_settings", &SOUNDS),
    defaulted("location_based_effects", &PLACED_LOCATIONS, Preset::EmptyList),
]);
