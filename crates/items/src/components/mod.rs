mod basics;
mod contents;
pub(crate) mod dispensing;
mod equipment;
mod predicates;
pub mod shared;
mod variants;

use calcite_data::registry;

use crate::schema::Schema;
use basics::*;
use contents::*;
use dispensing::DISPENSE_BEHAVIOR;
pub(crate) use contents::TRIM_PATTERN;
use equipment::*;
pub(crate) use predicates::{INT_BOUNDS, any_bounds};
use predicates::ADVENTURE_PREDICATE;
pub(crate) use predicates::ITEM_PREDICATE;
pub(crate) use predicates::{PREDICATE_TYPES, kind_of};
use shared::*;
use variants::*;

const REGISTRY: &str = "minecraft:data_component_type";

pub struct ComponentType {
    pub name: &'static str,
    pub schema: &'static Schema,
    pub persistent: bool,
    pub nbt_on_wire: bool,
}

const fn synced(name: &'static str, schema: &'static Schema) -> ComponentType {
    ComponentType {
        name,
        schema,
        persistent: true,
        nbt_on_wire: false,
    }
}

const fn unsynced(name: &'static str, schema: &'static Schema) -> ComponentType {
    ComponentType {
        name,
        schema,
        persistent: true,
        nbt_on_wire: true,
    }
}

const fn transient(name: &'static str, schema: &'static Schema) -> ComponentType {
    ComponentType {
        name,
        schema,
        persistent: false,
        nbt_on_wire: false,
    }
}

static TYPES: [ComponentType; 123] = [
    unsynced("minecraft:custom_data", &COMPOUND),
    synced("minecraft:max_stack_size", &STACK_COUNT),
    synced("minecraft:max_damage", &POSITIVE_INT),
    synced("minecraft:damage", &NON_NEGATIVE_INT),
    synced("minecraft:unbreakable", &UNIT),
    synced("minecraft:use_effects", &USE_EFFECTS),
    synced("minecraft:custom_name", &TEXT),
    synced("minecraft:minimum_attack_charge", &UNIT_FLOAT),
    synced("minecraft:damage_type", &DAMAGE_TYPE),
    synced("minecraft:item_name", &TEXT),
    synced("minecraft:item_model", &IDENTIFIER),
    synced("minecraft:lore", &LORE),
    synced("minecraft:rarity", &RARITY),
    synced("minecraft:enchantments", &ENCHANTMENTS),
    synced("minecraft:can_place_on", &ADVENTURE_PREDICATE),
    synced("minecraft:can_break", &ADVENTURE_PREDICATE),
    synced("minecraft:attribute_modifiers", &ATTRIBUTE_MODIFIERS),
    synced("minecraft:custom_model_data", &CUSTOM_MODEL_DATA),
    synced("minecraft:tooltip_display", &TOOLTIP_DISPLAY),
    synced("minecraft:repair_cost", &NON_NEGATIVE_INT),
    transient("minecraft:creative_slot_lock", &UNIT),
    synced("minecraft:enchantment_glint_override", &BOOL),
    unsynced("minecraft:intangible_projectile", &UNIT),
    synced("minecraft:food", &FOOD),
    synced("minecraft:consumable", &CONSUMABLE),
    synced("minecraft:use_remainder", &TEMPLATE),
    synced("minecraft:use_cooldown", &USE_COOLDOWN),
    synced("minecraft:damage_resistant", &DAMAGE_RESISTANT),
    synced("minecraft:tool", &TOOL),
    synced("minecraft:weapon", &WEAPON),
    synced("minecraft:attack_range", &ATTACK_RANGE),
    synced("minecraft:enchantable", &ENCHANTABLE),
    synced("minecraft:equippable", &EQUIPPABLE),
    synced("minecraft:repairable", &REPAIRABLE),
    synced("minecraft:glider", &UNIT),
    synced("minecraft:tooltip_style", &IDENTIFIER),
    synced("minecraft:death_protection", &DEATH_PROTECTION),
    synced("minecraft:blocks_attacks", &BLOCKS_ATTACKS),
    synced("minecraft:piercing_weapon", &PIERCING_WEAPON),
    synced("minecraft:kinetic_weapon", &KINETIC_WEAPON),
    synced("minecraft:attack_animation", &SWING_ANIMATION),
    synced("minecraft:interact_animation", &SWING_ANIMATION),
    transient("minecraft:additional_trade_cost", &INT),
    synced("minecraft:block_transformer", &BLOCK_TRANSFORMER),
    synced("minecraft:villager_food", &VILLAGER_FOOD),
    unsynced("minecraft:dispense_behavior", &DISPENSE_BEHAVIOR),
    synced("minecraft:stored_enchantments", &ENCHANTMENTS),
    synced("minecraft:dye", &DYE_COLOR),
    synced("minecraft:dyed_color", &RGB),
    synced("minecraft:map_id", &INT),
    unsynced("minecraft:map_decorations", &MAP_DECORATIONS),
    transient("minecraft:map_post_processing", &MAP_POST_PROCESSING),
    synced("minecraft:charged_projectiles", &CHARGED_PROJECTILES),
    synced("minecraft:bundle_contents", &TEMPLATES),
    synced("minecraft:potion_contents", &POTION_CONTENTS),
    synced("minecraft:potion_duration_scale", &NON_NEGATIVE_FLOAT),
    synced("minecraft:suspicious_stew_effects", &SUSPICIOUS_STEW_EFFECTS),
    synced("minecraft:writable_book_content", &WRITABLE_BOOK_CONTENT),
    synced("minecraft:written_book_content", &WRITTEN_BOOK_CONTENT),
    synced("minecraft:trim", &TRIM),
    unsynced("minecraft:debug_stick_state", &DEBUG_STICK_STATE),
    synced("minecraft:entity_data", &ENTITY_DATA),
    synced("minecraft:bucket_entity_data", &COMPOUND),
    synced("minecraft:block_entity_data", &BLOCK_ENTITY_DATA),
    synced("minecraft:instrument", &INSTRUMENT),
    synced("minecraft:provides_trim_material", &TRIM_MATERIAL),
    synced("minecraft:ominous_bottle_amplifier", &OMINOUS_BOTTLE_AMPLIFIER),
    synced("minecraft:jukebox_playable", &JUKEBOX_PLAYABLE),
    synced("minecraft:provides_banner_patterns", &BANNER_PATTERN_SET),
    unsynced("minecraft:recipes", &RECIPES),
    synced("minecraft:lodestone_tracker", &LODESTONE_TRACKER),
    synced("minecraft:firework_explosion", &FIREWORK_EXPLOSION),
    synced("minecraft:fireworks", &FIREWORKS),
    synced("minecraft:profile", &PROFILE),
    synced("minecraft:note_block_sound", &IDENTIFIER),
    synced("minecraft:banner_patterns", &BANNER_PATTERNS),
    synced("minecraft:base_color", &DYE_COLOR),
    synced("minecraft:pot_decorations", &POT_DECORATIONS),
    synced("minecraft:container", &CONTAINER),
    synced("minecraft:block_state", &BLOCK_STATE),
    synced("minecraft:bees", &BEES),
    synced("minecraft:sulfur_cube_content", &TEMPLATE),
    unsynced("minecraft:lock", &ITEM_PREDICATE),
    unsynced("minecraft:container_loot", &CONTAINER_LOOT),
    synced("minecraft:break_sound", &SOUND_EVENT),
    synced("minecraft:compostable", &COMPOSTABLE),
    synced("minecraft:cooking_fuel", &COOKING_FUEL),
    synced("minecraft:brewing_fuel", &BREWING_FUEL),
    synced("minecraft:mob_visibility", &MOB_VISIBILITY),
    synced("minecraft:villager/variant", &VILLAGER_TYPE),
    synced("minecraft:wolf/variant", &WOLF_VARIANT),
    synced("minecraft:wolf/sound_variant", &WOLF_SOUND_VARIANT),
    synced("minecraft:wolf/collar", &DYE_COLOR),
    synced("minecraft:fox/variant", &FOX),
    synced("minecraft:salmon/size", &SALMON),
    synced("minecraft:parrot/variant", &PARROT),
    synced("minecraft:tropical_fish/pattern", &TROPICAL_FISH_PATTERN),
    synced("minecraft:tropical_fish/base_color", &DYE_COLOR),
    synced("minecraft:tropical_fish/pattern_color", &DYE_COLOR),
    synced("minecraft:mooshroom/variant", &MOOSHROOM),
    synced("minecraft:rabbit/variant", &RABBIT),
    synced("minecraft:pig/variant", &PIG_VARIANT),
    synced("minecraft:pig/sound_variant", &PIG_SOUND_VARIANT),
    synced("minecraft:cow/variant", &COW_VARIANT),
    synced("minecraft:cow/sound_variant", &COW_SOUND_VARIANT),
    synced("minecraft:chicken/variant", &CHICKEN_VARIANT),
    synced("minecraft:chicken/sound_variant", &CHICKEN_SOUND_VARIANT),
    synced("minecraft:zombie_nautilus/variant", &ZOMBIE_NAUTILUS_VARIANT),
    synced("minecraft:frog/variant", &FROG_VARIANT),
    synced("minecraft:horse/variant", &HORSE),
    synced("minecraft:painting/variant", &PAINTING),
    synced("minecraft:llama/variant", &LLAMA),
    synced("minecraft:axolotl/variant", &AXOLOTL),
    synced("minecraft:cat/variant", &CAT_VARIANT),
    synced("minecraft:cat/sound_variant", &CAT_SOUND_VARIANT),
    synced("minecraft:cat/collar", &DYE_COLOR),
    synced("minecraft:sheep/color", &DYE_COLOR),
    synced("minecraft:shulker/color", &DYE_COLOR),
    synced("minecraft:provides_pottery_pattern", &POTTERY_PATTERN),
    synced("minecraft:sign_text_front", &SIGN_TEXT),
    synced("minecraft:sign_text_back", &SIGN_TEXT),
    synced("minecraft:waxed", &UNIT),
    synced("minecraft:cushion/color", &DYE_COLOR),
];

static OMINOUS_BOTTLE_AMPLIFIER: Schema = crate::schema::int_range(0, 4);
static VILLAGER_TYPE: Schema = crate::schema::reference("minecraft:villager_type");
static WOLF_VARIANT: Schema = crate::schema::reference("minecraft:wolf_variant");
static WOLF_SOUND_VARIANT: Schema = crate::schema::reference("minecraft:wolf_sound_variant");
static PIG_VARIANT: Schema = crate::schema::reference("minecraft:pig_variant");
static PIG_SOUND_VARIANT: Schema = crate::schema::reference("minecraft:pig_sound_variant");
static COW_VARIANT: Schema = crate::schema::reference("minecraft:cow_variant");
static COW_SOUND_VARIANT: Schema = crate::schema::reference("minecraft:cow_sound_variant");
static CHICKEN_VARIANT: Schema = crate::schema::reference("minecraft:chicken_variant");
static CHICKEN_SOUND_VARIANT: Schema = crate::schema::reference("minecraft:chicken_sound_variant");
static ZOMBIE_NAUTILUS_VARIANT: Schema =
    crate::schema::reference("minecraft:zombie_nautilus_variant");
static FROG_VARIANT: Schema = crate::schema::reference("minecraft:frog_variant");
static CAT_VARIANT: Schema = crate::schema::reference("minecraft:cat_variant");
static CAT_SOUND_VARIANT: Schema = crate::schema::reference("minecraft:cat_sound_variant");
static POTTERY_PATTERN: Schema = crate::schema::reference("minecraft:decorated_pot_pattern");

pub fn component(id: u16) -> &'static ComponentType {
    &TYPES[usize::from(id)]
}

pub fn all() -> impl Iterator<Item = &'static ComponentType> {
    TYPES.iter()
}

pub fn id_of(name: &str) -> Option<u16> {
    registry(REGISTRY)?.id_of(name).map(|id| id as u16)
}

pub fn check() -> Result<(), String> {
    let registry = registry(REGISTRY).ok_or_else(|| format!("{REGISTRY} is missing"))?;
    if registry.entries.len() != TYPES.len() {
        return Err(format!(
            "{REGISTRY} has {} entries but {} component types are known",
            registry.entries.len(),
            TYPES.len()
        ));
    }
    for (component, name) in TYPES.iter().zip(registry.entries) {
        if component.name != *name {
            return Err(format!("component {} is listed where {name} belongs", component.name));
        }
    }
    let mut visited = Vec::new();
    for component in &TYPES {
        crate::check::schema(component.schema, &mut visited)
            .map_err(|problem| format!("component {}: {problem}", component.name))?;
    }
    Ok(())
}
