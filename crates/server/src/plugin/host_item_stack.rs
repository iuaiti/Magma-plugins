use calcite_data::registry;
use calcite_items::{
    ItemStack, Patch, Value, component_id, read_component_bytes, wire_component_bytes,
};
use calcite_nbt::{Compound, Tag};
use wasmtime::component::{HasSelf, Linker, Resource};

use crate::plugin::bindings::generated::pumpkin::plugin::attributes::{
    Attribute, AttributeModifier, ModifierOperation,
};
use crate::plugin::bindings::generated::pumpkin::plugin::common::NbtTree;
use crate::plugin::bindings::generated::pumpkin::plugin::data_components::DataComponent;
use crate::plugin::bindings::generated::pumpkin::plugin::enchantments::{
    AttributeModifierSlot, Enchantment,
};
use crate::plugin::bindings::generated::pumpkin::plugin::item_stack::{
    CustomEnchantmentValue, DataComponentValue, EnchantmentValue, Host, HostItemStack,
    ItemAttributeModifier, ItemStack as WitItemStack,
};
use crate::plugin::bindings::generated::pumpkin::plugin::text::TextComponent;
use crate::plugin::host_text::PluginText;
use crate::plugin::host_world::{stored_nbt_from_wit, wit_nbt_from_stored};
use crate::plugin::state::{PluginState, stored_nbt_from_tag, tag_from_stored_nbt};

const ITEMS_REGISTRY: &str = "minecraft:item";
const ENCHANTMENT_REGISTRY: &str = "minecraft:enchantment";
const ATTRIBUTE_REGISTRY: &str = "minecraft:attribute";
const ENCHANTED_BOOK: &str = "minecraft:enchanted_book";
const ENCHANTMENTS_COMP: &str = "minecraft:enchantments";
const STORED_ENCHANTMENTS_COMP: &str = "minecraft:stored_enchantments";
const CUSTOM_DATA_COMP: &str = "minecraft:custom_data";
const CUSTOM_NAME_COMP: &str = "minecraft:custom_name";
const LORE_COMP: &str = "minecraft:lore";
const ATTRIBUTE_MODIFIERS_COMP: &str = "minecraft:attribute_modifiers";
const CUSTOM_ENCHANTS_KEY: &str = "pumpkin_custom_enchantments";

pub(crate) fn register_item_stack(linker: &mut Linker<PluginState>) -> wasmtime::Result<()> {
    crate::plugin::bindings::generated::pumpkin::plugin::item_stack::add_to_linker::<_, HasSelf<_>>(
        linker,
        |state| state,
    )
}

fn normalize_key(key: &str) -> String {
    if key.contains(':') {
        key.to_owned()
    } else {
        format!("minecraft:{key}")
    }
}

pub(crate) fn item_registry_key(item_id: u32) -> String {
    registry(ITEMS_REGISTRY)
        .and_then(|reg| reg.entries.get(item_id as usize).copied())
        .unwrap_or("minecraft:air")
        .to_owned()
}

fn enchantments_component_name(stack: &ItemStack) -> &'static str {
    let enchanted_book = registry(ITEMS_REGISTRY).and_then(|reg| reg.id_of(ENCHANTED_BOOK));
    if enchanted_book == Some(stack.item as usize) {
        STORED_ENCHANTMENTS_COMP
    } else {
        ENCHANTMENTS_COMP
    }
}

fn custom_data_compound(stack: &ItemStack) -> Option<&Compound> {
    match stack.component(CUSTOM_DATA_COMP) {
        Some(Value::Nbt(Tag::Compound(comp))) => Some(comp),
        _ => None,
    }
}

fn mutate_custom_data(stack: &mut ItemStack, f: impl FnOnce(&mut Compound)) {
    let mut root = custom_data_compound(stack)
        .map(Compound::copy)
        .unwrap_or_default();
    f(&mut root);
    if root.is_empty() {
        stack.remove_component(CUSTOM_DATA_COMP);
    } else {
        stack.set_component(CUSTOM_DATA_COMP, Value::Nbt(Tag::Compound(root)));
    }
}

fn slot_to_index(slot: AttributeModifierSlot) -> u16 {
    match slot {
        AttributeModifierSlot::Any => 0,
        AttributeModifierSlot::MainHand => 1,
        AttributeModifierSlot::OffHand => 2,
        AttributeModifierSlot::Hand => 3,
        AttributeModifierSlot::Feet => 4,
        AttributeModifierSlot::Legs => 5,
        AttributeModifierSlot::Chest => 6,
        AttributeModifierSlot::Head => 7,
        AttributeModifierSlot::Armor => 8,
        AttributeModifierSlot::Body => 9,
        AttributeModifierSlot::Saddle => 10,
    }
}

fn slot_from_index(index: u16) -> AttributeModifierSlot {
    match index {
        1 => AttributeModifierSlot::MainHand,
        2 => AttributeModifierSlot::OffHand,
        3 => AttributeModifierSlot::Hand,
        4 => AttributeModifierSlot::Feet,
        5 => AttributeModifierSlot::Legs,
        6 => AttributeModifierSlot::Chest,
        7 => AttributeModifierSlot::Head,
        8 => AttributeModifierSlot::Armor,
        9 => AttributeModifierSlot::Body,
        10 => AttributeModifierSlot::Saddle,
        _ => AttributeModifierSlot::Any,
    }
}

fn op_to_index(op: ModifierOperation) -> u16 {
    match op {
        ModifierOperation::Add => 0,
        ModifierOperation::MultiplyBase => 1,
        ModifierOperation::MultiplyTotal => 2,
    }
}

fn op_from_index(index: u16) -> ModifierOperation {
    match index {
        1 => ModifierOperation::MultiplyBase,
        2 => ModifierOperation::MultiplyTotal,
        _ => ModifierOperation::Add,
    }
}

fn enchantment_name(ench: Enchantment) -> &'static str {
    match ench {
        Enchantment::AquaAffinity => "minecraft:aqua_affinity",
        Enchantment::BaneOfArthropods => "minecraft:bane_of_arthropods",
        Enchantment::BindingCurse => "minecraft:binding_curse",
        Enchantment::BlastProtection => "minecraft:blast_protection",
        Enchantment::Breach => "minecraft:breach",
        Enchantment::Channeling => "minecraft:channeling",
        Enchantment::Density => "minecraft:density",
        Enchantment::DepthStrider => "minecraft:depth_strider",
        Enchantment::Efficiency => "minecraft:efficiency",
        Enchantment::FeatherFalling => "minecraft:feather_falling",
        Enchantment::FireAspect => "minecraft:fire_aspect",
        Enchantment::FireProtection => "minecraft:fire_protection",
        Enchantment::Flame => "minecraft:flame",
        Enchantment::Fortune => "minecraft:fortune",
        Enchantment::FrostWalker => "minecraft:frost_walker",
        Enchantment::Impaling => "minecraft:impaling",
        Enchantment::Infinity => "minecraft:infinity",
        Enchantment::Knockback => "minecraft:knockback",
        Enchantment::Looting => "minecraft:looting",
        Enchantment::Loyalty => "minecraft:loyalty",
        Enchantment::LuckOfTheSea => "minecraft:luck_of_the_sea",
        Enchantment::Lunge => "minecraft:lunge",
        Enchantment::Lure => "minecraft:lure",
        Enchantment::Mending => "minecraft:mending",
        Enchantment::Multishot => "minecraft:multishot",
        Enchantment::Piercing => "minecraft:piercing",
        Enchantment::Power => "minecraft:power",
        Enchantment::ProjectileProtection => "minecraft:projectile_protection",
        Enchantment::Protection => "minecraft:protection",
        Enchantment::Punch => "minecraft:punch",
        Enchantment::QuickCharge => "minecraft:quick_charge",
        Enchantment::Respiration => "minecraft:respiration",
        Enchantment::Riptide => "minecraft:riptide",
        Enchantment::Sharpness => "minecraft:sharpness",
        Enchantment::SilkTouch => "minecraft:silk_touch",
        Enchantment::Smite => "minecraft:smite",
        Enchantment::SoulSpeed => "minecraft:soul_speed",
        Enchantment::SweepingEdge => "minecraft:sweeping_edge",
        Enchantment::SwiftSneak => "minecraft:swift_sneak",
        Enchantment::Thorns => "minecraft:thorns",
        Enchantment::Unbreaking => "minecraft:unbreaking",
        Enchantment::VanishingCurse => "minecraft:vanishing_curse",
        Enchantment::WindBurst => "minecraft:wind_burst",
    }
}

fn enchantment_from_name(name: &str) -> Option<Enchantment> {
    Some(match name {
        "minecraft:aqua_affinity" => Enchantment::AquaAffinity,
        "minecraft:bane_of_arthropods" => Enchantment::BaneOfArthropods,
        "minecraft:binding_curse" => Enchantment::BindingCurse,
        "minecraft:blast_protection" => Enchantment::BlastProtection,
        "minecraft:breach" => Enchantment::Breach,
        "minecraft:channeling" => Enchantment::Channeling,
        "minecraft:density" => Enchantment::Density,
        "minecraft:depth_strider" => Enchantment::DepthStrider,
        "minecraft:efficiency" => Enchantment::Efficiency,
        "minecraft:feather_falling" => Enchantment::FeatherFalling,
        "minecraft:fire_aspect" => Enchantment::FireAspect,
        "minecraft:fire_protection" => Enchantment::FireProtection,
        "minecraft:flame" => Enchantment::Flame,
        "minecraft:fortune" => Enchantment::Fortune,
        "minecraft:frost_walker" => Enchantment::FrostWalker,
        "minecraft:impaling" => Enchantment::Impaling,
        "minecraft:infinity" => Enchantment::Infinity,
        "minecraft:knockback" => Enchantment::Knockback,
        "minecraft:looting" => Enchantment::Looting,
        "minecraft:loyalty" => Enchantment::Loyalty,
        "minecraft:luck_of_the_sea" => Enchantment::LuckOfTheSea,
        "minecraft:lunge" => Enchantment::Lunge,
        "minecraft:lure" => Enchantment::Lure,
        "minecraft:mending" => Enchantment::Mending,
        "minecraft:multishot" => Enchantment::Multishot,
        "minecraft:piercing" => Enchantment::Piercing,
        "minecraft:power" => Enchantment::Power,
        "minecraft:projectile_protection" => Enchantment::ProjectileProtection,
        "minecraft:protection" => Enchantment::Protection,
        "minecraft:punch" => Enchantment::Punch,
        "minecraft:quick_charge" => Enchantment::QuickCharge,
        "minecraft:respiration" => Enchantment::Respiration,
        "minecraft:riptide" => Enchantment::Riptide,
        "minecraft:sharpness" => Enchantment::Sharpness,
        "minecraft:silk_touch" => Enchantment::SilkTouch,
        "minecraft:smite" => Enchantment::Smite,
        "minecraft:soul_speed" => Enchantment::SoulSpeed,
        "minecraft:sweeping_edge" => Enchantment::SweepingEdge,
        "minecraft:swift_sneak" => Enchantment::SwiftSneak,
        "minecraft:thorns" => Enchantment::Thorns,
        "minecraft:unbreaking" => Enchantment::Unbreaking,
        "minecraft:vanishing_curse" => Enchantment::VanishingCurse,
        "minecraft:wind_burst" => Enchantment::WindBurst,
        _ => return None,
    })
}

fn attribute_name(attr: Attribute) -> &'static str {
    match attr {
        Attribute::AirDragModifier => "minecraft:air_drag_modifier",
        Attribute::Armor => "minecraft:armor",
        Attribute::ArmorToughness => "minecraft:armor_toughness",
        Attribute::AttackDamage => "minecraft:attack_damage",
        Attribute::AttackKnockback => "minecraft:attack_knockback",
        Attribute::AttackSpeed => "minecraft:attack_speed",
        Attribute::BelowNameDistance => "minecraft:below_name_distance",
        Attribute::BlockBreakSpeed => "minecraft:block_break_speed",
        Attribute::BlockInteractionRange => "minecraft:block_interaction_range",
        Attribute::Bounciness => "minecraft:bounciness",
        Attribute::BurningTime => "minecraft:burning_time",
        Attribute::CameraDistance => "minecraft:camera_distance",
        Attribute::ExplosionKnockbackResistance => "minecraft:explosion_knockback_resistance",
        Attribute::EntityInteractionRange => "minecraft:entity_interaction_range",
        Attribute::FallDamageMultiplier => "minecraft:fall_damage_multiplier",
        Attribute::FlyingSpeed => "minecraft:flying_speed",
        Attribute::FollowRange => "minecraft:follow_range",
        Attribute::FrictionModifier => "minecraft:friction_modifier",
        Attribute::Gravity => "minecraft:gravity",
        Attribute::JumpStrength => "minecraft:jump_strength",
        Attribute::KnockbackResistance => "minecraft:knockback_resistance",
        Attribute::Luck => "minecraft:luck",
        Attribute::MaxAbsorption => "minecraft:max_absorption",
        Attribute::MaxHealth => "minecraft:max_health",
        Attribute::MiningEfficiency => "minecraft:mining_efficiency",
        Attribute::MovementEfficiency => "minecraft:movement_efficiency",
        Attribute::MovementSpeed => "minecraft:movement_speed",
        Attribute::NameTagDistance => "minecraft:name_tag_distance",
        Attribute::OxygenBonus => "minecraft:oxygen_bonus",
        Attribute::SafeFallDistance => "minecraft:safe_fall_distance",
        Attribute::Scale => "minecraft:scale",
        Attribute::SneakingSpeed => "minecraft:sneaking_speed",
        Attribute::SpawnReinforcements => "minecraft:spawn_reinforcements",
        Attribute::StepHeight => "minecraft:step_height",
        Attribute::SubmergedMiningSpeed => "minecraft:submerged_mining_speed",
        Attribute::SweepingDamageRatio => "minecraft:sweeping_damage_ratio",
        Attribute::TemptRange => "minecraft:tempt_range",
        Attribute::WaterMovementEfficiency => "minecraft:water_movement_efficiency",
        Attribute::WaypointTransmitRange => "minecraft:waypoint_transmit_range",
        Attribute::WaypointReceiveRange => "minecraft:waypoint_receive_range",
    }
}

fn attribute_from_name(name: &str) -> Option<Attribute> {
    Some(match name {
        "minecraft:air_drag_modifier" => Attribute::AirDragModifier,
        "minecraft:armor" => Attribute::Armor,
        "minecraft:armor_toughness" => Attribute::ArmorToughness,
        "minecraft:attack_damage" => Attribute::AttackDamage,
        "minecraft:attack_knockback" => Attribute::AttackKnockback,
        "minecraft:attack_speed" => Attribute::AttackSpeed,
        "minecraft:below_name_distance" => Attribute::BelowNameDistance,
        "minecraft:block_break_speed" => Attribute::BlockBreakSpeed,
        "minecraft:block_interaction_range" => Attribute::BlockInteractionRange,
        "minecraft:bounciness" => Attribute::Bounciness,
        "minecraft:burning_time" => Attribute::BurningTime,
        "minecraft:camera_distance" => Attribute::CameraDistance,
        "minecraft:explosion_knockback_resistance" => Attribute::ExplosionKnockbackResistance,
        "minecraft:entity_interaction_range" => Attribute::EntityInteractionRange,
        "minecraft:fall_damage_multiplier" => Attribute::FallDamageMultiplier,
        "minecraft:flying_speed" => Attribute::FlyingSpeed,
        "minecraft:follow_range" => Attribute::FollowRange,
        "minecraft:friction_modifier" => Attribute::FrictionModifier,
        "minecraft:gravity" => Attribute::Gravity,
        "minecraft:jump_strength" => Attribute::JumpStrength,
        "minecraft:knockback_resistance" => Attribute::KnockbackResistance,
        "minecraft:luck" => Attribute::Luck,
        "minecraft:max_absorption" => Attribute::MaxAbsorption,
        "minecraft:max_health" => Attribute::MaxHealth,
        "minecraft:mining_efficiency" => Attribute::MiningEfficiency,
        "minecraft:movement_efficiency" => Attribute::MovementEfficiency,
        "minecraft:movement_speed" => Attribute::MovementSpeed,
        "minecraft:name_tag_distance" => Attribute::NameTagDistance,
        "minecraft:oxygen_bonus" => Attribute::OxygenBonus,
        "minecraft:safe_fall_distance" => Attribute::SafeFallDistance,
        "minecraft:scale" => Attribute::Scale,
        "minecraft:sneaking_speed" => Attribute::SneakingSpeed,
        "minecraft:spawn_reinforcements" => Attribute::SpawnReinforcements,
        "minecraft:step_height" => Attribute::StepHeight,
        "minecraft:submerged_mining_speed" => Attribute::SubmergedMiningSpeed,
        "minecraft:sweeping_damage_ratio" => Attribute::SweepingDamageRatio,
        "minecraft:tempt_range" => Attribute::TemptRange,
        "minecraft:water_movement_efficiency" => Attribute::WaterMovementEfficiency,
        "minecraft:waypoint_transmit_range" => Attribute::WaypointTransmitRange,
        "minecraft:waypoint_receive_range" => Attribute::WaypointReceiveRange,
        _ => return None,
    })
}

pub(crate) fn data_component_name(component: DataComponent) -> &'static str {
    match component {
        DataComponent::CustomData => "minecraft:custom_data",
        DataComponent::MaxStackSize => "minecraft:max_stack_size",
        DataComponent::MaxDamage => "minecraft:max_damage",
        DataComponent::Damage => "minecraft:damage",
        DataComponent::Unbreakable => "minecraft:unbreakable",
        DataComponent::UseEffects => "minecraft:use_effects",
        DataComponent::CustomName => "minecraft:custom_name",
        DataComponent::MinimumAttackCharge => "minecraft:minimum_attack_charge",
        DataComponent::DamageType => "minecraft:damage_type",
        DataComponent::ItemName => "minecraft:item_name",
        DataComponent::ItemModel => "minecraft:item_model",
        DataComponent::Lore => "minecraft:lore",
        DataComponent::Rarity => "minecraft:rarity",
        DataComponent::Enchantments => "minecraft:enchantments",
        DataComponent::CanPlaceOn => "minecraft:can_place_on",
        DataComponent::CanBreak => "minecraft:can_break",
        DataComponent::AttributeModifiers => "minecraft:attribute_modifiers",
        DataComponent::CustomModelData => "minecraft:custom_model_data",
        DataComponent::TooltipDisplay => "minecraft:tooltip_display",
        DataComponent::RepairCost => "minecraft:repair_cost",
        DataComponent::CreativeSlotLock => "minecraft:creative_slot_lock",
        DataComponent::EnchantmentGlintOverride => "minecraft:enchantment_glint_override",
        DataComponent::IntangibleProjectile => "minecraft:intangible_projectile",
        DataComponent::Food => "minecraft:food",
        DataComponent::Consumable => "minecraft:consumable",
        DataComponent::UseRemainder => "minecraft:use_remainder",
        DataComponent::UseCooldown => "minecraft:use_cooldown",
        DataComponent::DamageResistant => "minecraft:damage_resistant",
        DataComponent::Tool => "minecraft:tool",
        DataComponent::Weapon => "minecraft:weapon",
        DataComponent::AttackRange => "minecraft:attack_range",
        DataComponent::Enchantable => "minecraft:enchantable",
        DataComponent::Equippable => "minecraft:equippable",
        DataComponent::Repairable => "minecraft:repairable",
        DataComponent::Glider => "minecraft:glider",
        DataComponent::TooltipStyle => "minecraft:tooltip_style",
        DataComponent::DeathProtection => "minecraft:death_protection",
        DataComponent::BlocksAttacks => "minecraft:blocks_attacks",
        DataComponent::PiercingWeapon => "minecraft:piercing_weapon",
        DataComponent::KineticWeapon => "minecraft:kinetic_weapon",
        DataComponent::AttackAnimation => "minecraft:attack_animation",
        DataComponent::InteractAnimation => "minecraft:interact_animation",
        DataComponent::AdditionalTradeCost => "minecraft:additional_trade_cost",
        DataComponent::BlockTransformer => "minecraft:block_transformer",
        DataComponent::VillagerFood => "minecraft:villager_food",
        DataComponent::StoredEnchantments => "minecraft:stored_enchantments",
        DataComponent::Dye => "minecraft:dye",
        DataComponent::DyedColor => "minecraft:dyed_color",
        DataComponent::MapId => "minecraft:map_id",
        DataComponent::MapDecorations => "minecraft:map_decorations",
        DataComponent::MapPostProcessing => "minecraft:map_post_processing",
        DataComponent::ChargedProjectiles => "minecraft:charged_projectiles",
        DataComponent::BundleContents => "minecraft:bundle_contents",
        DataComponent::PotionContents => "minecraft:potion_contents",
        DataComponent::PotionDurationScale => "minecraft:potion_duration_scale",
        DataComponent::SuspiciousStewEffects => "minecraft:suspicious_stew_effects",
        DataComponent::WritableBookContent => "minecraft:writable_book_content",
        DataComponent::WrittenBookContent => "minecraft:written_book_content",
        DataComponent::Trim => "minecraft:trim",
        DataComponent::DebugStickState => "minecraft:debug_stick_state",
        DataComponent::EntityData => "minecraft:entity_data",
        DataComponent::BucketEntityData => "minecraft:bucket_entity_data",
        DataComponent::BlockEntityData => "minecraft:block_entity_data",
        DataComponent::Instrument => "minecraft:instrument",
        DataComponent::ProvidesTrimMaterial => "minecraft:provides_trim_material",
        DataComponent::OminousBottleAmplifier => "minecraft:ominous_bottle_amplifier",
        DataComponent::JukeboxPlayable => "minecraft:jukebox_playable",
        DataComponent::ProvidesBannerPatterns => "minecraft:provides_banner_patterns",
        DataComponent::Recipes => "minecraft:recipes",
        DataComponent::LodestoneTracker => "minecraft:lodestone_tracker",
        DataComponent::FireworkExplosion => "minecraft:firework_explosion",
        DataComponent::Fireworks => "minecraft:fireworks",
        DataComponent::Profile => "minecraft:profile",
        DataComponent::NoteBlockSound => "minecraft:note_block_sound",
        DataComponent::BannerPatterns => "minecraft:banner_patterns",
        DataComponent::BaseColor => "minecraft:base_color",
        DataComponent::PotDecorations => "minecraft:pot_decorations",
        DataComponent::Container => "minecraft:container",
        DataComponent::BlockState => "minecraft:block_state",
        DataComponent::Bees => "minecraft:bees",
        DataComponent::SulfurCubeContent => "minecraft:sulfur_cube_content",
        DataComponent::Lock => "minecraft:lock",
        DataComponent::ContainerLoot => "minecraft:container_loot",
        DataComponent::BreakSound => "minecraft:break_sound",
        DataComponent::Compostable => "minecraft:compostable",
        DataComponent::CookingFuel => "minecraft:cooking_fuel",
        DataComponent::BrewingFuel => "minecraft:brewing_fuel",
        DataComponent::MobVisibility => "minecraft:mob_visibility",
        DataComponent::VillagerVariant => "minecraft:villager/variant",
        DataComponent::WolfVariant => "minecraft:wolf/variant",
        DataComponent::WolfSoundVariant => "minecraft:wolf/sound_variant",
        DataComponent::WolfCollar => "minecraft:wolf/collar",
        DataComponent::FoxVariant => "minecraft:fox/variant",
        DataComponent::SalmonSize => "minecraft:salmon/size",
        DataComponent::ParrotVariant => "minecraft:parrot/variant",
        DataComponent::TropicalFishPattern => "minecraft:tropical_fish/pattern",
        DataComponent::TropicalFishBaseColor => "minecraft:tropical_fish/base_color",
        DataComponent::TropicalFishPatternColor => "minecraft:tropical_fish/pattern_color",
        DataComponent::MooshroomVariant => "minecraft:mooshroom/variant",
        DataComponent::RabbitVariant => "minecraft:rabbit/variant",
        DataComponent::PigVariant => "minecraft:pig/variant",
        DataComponent::PigSoundVariant => "minecraft:pig/sound_variant",
        DataComponent::CowVariant => "minecraft:cow/variant",
        DataComponent::CowSoundVariant => "minecraft:cow/sound_variant",
        DataComponent::ChickenVariant => "minecraft:chicken/variant",
        DataComponent::ChickenSoundVariant => "minecraft:chicken/sound_variant",
        DataComponent::ZombieNautilusVariant => "minecraft:zombie_nautilus/variant",
        DataComponent::FrogVariant => "minecraft:frog/variant",
        DataComponent::HorseVariant => "minecraft:horse/variant",
        DataComponent::PaintingVariant => "minecraft:painting/variant",
        DataComponent::LlamaVariant => "minecraft:llama/variant",
        DataComponent::AxolotlVariant => "minecraft:axolotl/variant",
        DataComponent::CatVariant => "minecraft:cat/variant",
        DataComponent::CatSoundVariant => "minecraft:cat/sound_variant",
        DataComponent::CatCollar => "minecraft:cat/collar",
        DataComponent::SheepColor => "minecraft:sheep/color",
        DataComponent::ShulkerColor => "minecraft:shulker/color",
        DataComponent::ProvidesPotteryPattern => "minecraft:provides_pottery_pattern",
        DataComponent::SignTextFront => "minecraft:sign_text_front",
        DataComponent::SignTextBack => "minecraft:sign_text_back",
        DataComponent::Waxed => "minecraft:waxed",
        DataComponent::CushionColor => "minecraft:cushion/color",
    }
}

pub(crate) const ALL_DATA_COMPONENTS: [DataComponent; 122] = [
    DataComponent::CustomData,
    DataComponent::MaxStackSize,
    DataComponent::MaxDamage,
    DataComponent::Damage,
    DataComponent::Unbreakable,
    DataComponent::UseEffects,
    DataComponent::CustomName,
    DataComponent::MinimumAttackCharge,
    DataComponent::DamageType,
    DataComponent::ItemName,
    DataComponent::ItemModel,
    DataComponent::Lore,
    DataComponent::Rarity,
    DataComponent::Enchantments,
    DataComponent::CanPlaceOn,
    DataComponent::CanBreak,
    DataComponent::AttributeModifiers,
    DataComponent::CustomModelData,
    DataComponent::TooltipDisplay,
    DataComponent::RepairCost,
    DataComponent::CreativeSlotLock,
    DataComponent::EnchantmentGlintOverride,
    DataComponent::IntangibleProjectile,
    DataComponent::Food,
    DataComponent::Consumable,
    DataComponent::UseRemainder,
    DataComponent::UseCooldown,
    DataComponent::DamageResistant,
    DataComponent::Tool,
    DataComponent::Weapon,
    DataComponent::AttackRange,
    DataComponent::Enchantable,
    DataComponent::Equippable,
    DataComponent::Repairable,
    DataComponent::Glider,
    DataComponent::TooltipStyle,
    DataComponent::DeathProtection,
    DataComponent::BlocksAttacks,
    DataComponent::PiercingWeapon,
    DataComponent::KineticWeapon,
    DataComponent::AttackAnimation,
    DataComponent::InteractAnimation,
    DataComponent::AdditionalTradeCost,
    DataComponent::BlockTransformer,
    DataComponent::VillagerFood,
    DataComponent::StoredEnchantments,
    DataComponent::Dye,
    DataComponent::DyedColor,
    DataComponent::MapId,
    DataComponent::MapDecorations,
    DataComponent::MapPostProcessing,
    DataComponent::ChargedProjectiles,
    DataComponent::BundleContents,
    DataComponent::PotionContents,
    DataComponent::PotionDurationScale,
    DataComponent::SuspiciousStewEffects,
    DataComponent::WritableBookContent,
    DataComponent::WrittenBookContent,
    DataComponent::Trim,
    DataComponent::DebugStickState,
    DataComponent::EntityData,
    DataComponent::BucketEntityData,
    DataComponent::BlockEntityData,
    DataComponent::Instrument,
    DataComponent::ProvidesTrimMaterial,
    DataComponent::OminousBottleAmplifier,
    DataComponent::JukeboxPlayable,
    DataComponent::ProvidesBannerPatterns,
    DataComponent::Recipes,
    DataComponent::LodestoneTracker,
    DataComponent::FireworkExplosion,
    DataComponent::Fireworks,
    DataComponent::Profile,
    DataComponent::NoteBlockSound,
    DataComponent::BannerPatterns,
    DataComponent::BaseColor,
    DataComponent::PotDecorations,
    DataComponent::Container,
    DataComponent::BlockState,
    DataComponent::Bees,
    DataComponent::SulfurCubeContent,
    DataComponent::Lock,
    DataComponent::ContainerLoot,
    DataComponent::BreakSound,
    DataComponent::Compostable,
    DataComponent::CookingFuel,
    DataComponent::BrewingFuel,
    DataComponent::MobVisibility,
    DataComponent::VillagerVariant,
    DataComponent::WolfVariant,
    DataComponent::WolfSoundVariant,
    DataComponent::WolfCollar,
    DataComponent::FoxVariant,
    DataComponent::SalmonSize,
    DataComponent::ParrotVariant,
    DataComponent::TropicalFishPattern,
    DataComponent::TropicalFishBaseColor,
    DataComponent::TropicalFishPatternColor,
    DataComponent::MooshroomVariant,
    DataComponent::RabbitVariant,
    DataComponent::PigVariant,
    DataComponent::PigSoundVariant,
    DataComponent::CowVariant,
    DataComponent::CowSoundVariant,
    DataComponent::ChickenVariant,
    DataComponent::ChickenSoundVariant,
    DataComponent::ZombieNautilusVariant,
    DataComponent::FrogVariant,
    DataComponent::HorseVariant,
    DataComponent::PaintingVariant,
    DataComponent::LlamaVariant,
    DataComponent::AxolotlVariant,
    DataComponent::CatVariant,
    DataComponent::CatSoundVariant,
    DataComponent::CatCollar,
    DataComponent::SheepColor,
    DataComponent::ShulkerColor,
    DataComponent::ProvidesPotteryPattern,
    DataComponent::SignTextFront,
    DataComponent::SignTextBack,
    DataComponent::Waxed,
    DataComponent::CushionColor,
];

impl Host for PluginState {}

impl HostItemStack for PluginState {
    fn new(&mut self, registry_key: String, count: u8) -> wasmtime::Result<Resource<WitItemStack>> {
        let normalized = normalize_key(&registry_key);
        let item_id = registry(ITEMS_REGISTRY)
            .and_then(|reg| reg.id_of(&normalized))
            .and_then(|id| u32::try_from(id).ok())
            .ok_or_else(|| wasmtime::format_err!("unknown item registry key '{normalized}'"))?;
        let stack = ItemStack::new(item_id, i32::from(count), Patch::default());
        Ok(self.push_item_stack(stack))
    }

    fn get_registry_key(&mut self, self_: Resource<WitItemStack>) -> wasmtime::Result<String> {
        let stack = self.get_item_stack(&self_)?;
        Ok(item_registry_key(stack.item))
    }

    fn get_count(&mut self, self_: Resource<WitItemStack>) -> wasmtime::Result<u8> {
        let stack = self.get_item_stack(&self_)?;
        Ok(u8::try_from(stack.count.clamp(0, 255)).unwrap_or(0))
    }

    fn set_count(&mut self, self_: Resource<WitItemStack>, count: u8) -> wasmtime::Result<()> {
        let stack = self.get_item_stack_mut(&self_)?;
        stack.count = i32::from(count);
        Ok(())
    }

    fn get_max_count(&mut self, self_: Resource<WitItemStack>) -> wasmtime::Result<u8> {
        let stack = self.get_item_stack(&self_)?;
        Ok(u8::try_from(stack.max_stack_size().clamp(1, 99)).unwrap_or(64))
    }

    fn get_enchantments(
        &mut self,
        self_: Resource<WitItemStack>,
    ) -> wasmtime::Result<Vec<EnchantmentValue>> {
        let stack = self.get_item_stack(&self_)?;
        let Some(reg) = registry(ENCHANTMENT_REGISTRY) else {
            return Ok(Vec::new());
        };
        Ok(stack
            .enchantments_for_crafting()
            .into_iter()
            .filter_map(|(id, level)| {
                let name = reg.entries.get(id as usize)?;
                let enchantment = enchantment_from_name(name)?;
                Some(EnchantmentValue {
                    enchantment,
                    level: u32::try_from(level.max(0)).unwrap_or(0),
                })
            })
            .collect())
    }

    fn add_enchantment(
        &mut self,
        self_: Resource<WitItemStack>,
        enchantment: Enchantment,
        level: u32,
    ) -> wasmtime::Result<()> {
        let ench_name = enchantment_name(enchantment);
        let ench_id = registry(ENCHANTMENT_REGISTRY)
            .and_then(|reg| reg.id_of(ench_name))
            .and_then(|id| u32::try_from(id).ok())
            .ok_or_else(|| wasmtime::format_err!("unknown enchantment '{ench_name}'"))?;
        let stack = self.get_item_stack_mut(&self_)?;
        let comp = enchantments_component_name(stack);
        let mut entries = stack.enchantments_for_crafting();
        if level == 0 {
            entries.retain(|(id, _)| *id != ench_id);
        } else {
            let clamped = i32::try_from(level.clamp(1, 255)).unwrap_or(255);
            match entries.iter_mut().find(|(id, _)| *id == ench_id) {
                Some((_, existing)) => *existing = clamped,
                None => entries.push((ench_id, clamped)),
            }
        }
        if entries.is_empty() {
            stack.remove_component(comp);
        } else {
            let map = entries
                .into_iter()
                .map(|(id, lvl)| (Value::Reference(id), Value::Int(lvl)))
                .collect();
            stack.set_component(comp, Value::Map(map));
        }
        Ok(())
    }

    fn remove_enchantment(
        &mut self,
        self_: Resource<WitItemStack>,
        enchantment: Enchantment,
    ) -> wasmtime::Result<()> {
        let ench_name = enchantment_name(enchantment);
        let Some(ench_id) = registry(ENCHANTMENT_REGISTRY)
            .and_then(|reg| reg.id_of(ench_name))
            .and_then(|id| u32::try_from(id).ok())
        else {
            return Ok(());
        };
        let stack = self.get_item_stack_mut(&self_)?;
        let comp = enchantments_component_name(stack);
        let mut entries = stack.enchantments_for_crafting();
        entries.retain(|(id, _)| *id != ench_id);
        if entries.is_empty() {
            stack.remove_component(comp);
        } else {
            let map = entries
                .into_iter()
                .map(|(id, lvl)| (Value::Reference(id), Value::Int(lvl)))
                .collect();
            stack.set_component(comp, Value::Map(map));
        }
        Ok(())
    }

    fn get_custom_enchantments(
        &mut self,
        self_: Resource<WitItemStack>,
    ) -> wasmtime::Result<Vec<CustomEnchantmentValue>> {
        let stack = self.get_item_stack(&self_)?;
        let Some(comp) = custom_data_compound(stack) else {
            return Ok(Vec::new());
        };
        let Some(Tag::Compound(ench_map)) = comp.get(CUSTOM_ENCHANTS_KEY) else {
            return Ok(Vec::new());
        };
        Ok(ench_map
            .iter_java_order()
            .filter_map(|(id, tag)| match tag {
                Tag::Int(level) if *level > 0 => Some(CustomEnchantmentValue {
                    enchantment_id: id.to_owned(),
                    level: u32::try_from(*level).unwrap_or(0),
                }),
                _ => None,
            })
            .collect())
    }

    fn add_custom_enchantment(
        &mut self,
        self_: Resource<WitItemStack>,
        enchantment_id: String,
        level: u32,
    ) -> wasmtime::Result<()> {
        let stack = self.get_item_stack_mut(&self_)?;
        mutate_custom_data(stack, |root| {
            if level == 0 {
                if let Some(Tag::Compound(map)) = root.get_mut(CUSTOM_ENCHANTS_KEY) {
                    map.remove(&enchantment_id);
                    if map.is_empty() {
                        root.remove(CUSTOM_ENCHANTS_KEY);
                    }
                }
                return;
            }
            let clamped = i32::try_from(level).unwrap_or(i32::MAX);
            match root.get_mut(CUSTOM_ENCHANTS_KEY) {
                Some(Tag::Compound(map)) => {
                    map.insert(enchantment_id, Tag::Int(clamped));
                }
                _ => {
                    let mut map = Compound::new();
                    map.insert(enchantment_id, Tag::Int(clamped));
                    root.insert(CUSTOM_ENCHANTS_KEY.to_owned(), Tag::Compound(map));
                }
            }
        });
        Ok(())
    }

    fn remove_custom_enchantment(
        &mut self,
        self_: Resource<WitItemStack>,
        enchantment_id: String,
    ) -> wasmtime::Result<()> {
        let stack = self.get_item_stack_mut(&self_)?;
        mutate_custom_data(stack, |root| {
            if let Some(Tag::Compound(map)) = root.get_mut(CUSTOM_ENCHANTS_KEY) {
                map.remove(&enchantment_id);
                if map.is_empty() {
                    root.remove(CUSTOM_ENCHANTS_KEY);
                }
            }
        });
        Ok(())
    }

    fn get_custom_enchantment_level(
        &mut self,
        self_: Resource<WitItemStack>,
        enchantment_id: String,
    ) -> wasmtime::Result<Option<u32>> {
        let stack = self.get_item_stack(&self_)?;
        Ok(
            custom_data_compound(stack).and_then(|comp| match comp.get(CUSTOM_ENCHANTS_KEY) {
                Some(Tag::Compound(map)) => match map.get(&enchantment_id) {
                    Some(Tag::Int(level)) if *level > 0 => u32::try_from(*level).ok(),
                    _ => None,
                },
                _ => None,
            }),
        )
    }

    fn has_custom_enchantment(
        &mut self,
        self_: Resource<WitItemStack>,
        enchantment_id: String,
    ) -> wasmtime::Result<bool> {
        Ok(self
            .get_custom_enchantment_level(self_, enchantment_id)?
            .is_some())
    }

    fn get_attribute_modifiers(
        &mut self,
        self_: Resource<WitItemStack>,
    ) -> wasmtime::Result<Vec<ItemAttributeModifier>> {
        let stack = self.get_item_stack(&self_)?;
        let Some(reg) = registry(ATTRIBUTE_REGISTRY) else {
            return Ok(Vec::new());
        };
        let Some(Value::List(entries)) = stack.component(ATTRIBUTE_MODIFIERS_COMP) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for entry in entries {
            let Value::Record(fields) = entry else {
                continue;
            };
            if let [
                Value::Reference(attr_id),
                Value::String(id),
                Value::Double(amount),
                Value::Enum(op),
                Value::Enum(slot),
                _,
            ] = fields.as_slice()
                && let Some(attr_name) = reg.entries.get(*attr_id as usize)
                && let Some(attribute) = attribute_from_name(attr_name)
            {
                out.push(ItemAttributeModifier {
                    attribute,
                    modifier: AttributeModifier {
                        id: id.clone(),
                        amount: *amount,
                        operation: op_from_index(*op),
                    },
                    slot: slot_from_index(*slot),
                });
            }
        }
        Ok(out)
    }

    fn add_attribute_modifier(
        &mut self,
        self_: Resource<WitItemStack>,
        modifier: ItemAttributeModifier,
    ) -> wasmtime::Result<()> {
        let attr_name = attribute_name(modifier.attribute);
        let attr_id = registry(ATTRIBUTE_REGISTRY)
            .and_then(|reg| reg.id_of(attr_name))
            .and_then(|id| u32::try_from(id).ok())
            .ok_or_else(|| wasmtime::format_err!("unknown attribute '{attr_name}'"))?;
        let entry = Value::Record(vec![
            Value::Reference(attr_id),
            Value::String(modifier.modifier.id),
            Value::Double(modifier.modifier.amount),
            Value::Enum(op_to_index(modifier.modifier.operation)),
            Value::Enum(slot_to_index(modifier.slot)),
            Value::Choice(0, Box::new(Value::Record(Vec::new()))),
        ]);
        let stack = self.get_item_stack_mut(&self_)?;
        let mut entries = match stack.component(ATTRIBUTE_MODIFIERS_COMP) {
            Some(Value::List(existing)) => existing.clone(),
            _ => Vec::new(),
        };
        entries.push(entry);
        stack.set_component(ATTRIBUTE_MODIFIERS_COMP, Value::List(entries));
        Ok(())
    }

    fn remove_attribute_modifiers(
        &mut self,
        self_: Resource<WitItemStack>,
        attribute: Attribute,
    ) -> wasmtime::Result<()> {
        let attr_name = attribute_name(attribute);
        let Some(attr_id) = registry(ATTRIBUTE_REGISTRY)
            .and_then(|reg| reg.id_of(attr_name))
            .and_then(|id| u32::try_from(id).ok())
        else {
            return Ok(());
        };
        let stack = self.get_item_stack_mut(&self_)?;
        let Some(Value::List(existing)) = stack.component(ATTRIBUTE_MODIFIERS_COMP).cloned() else {
            return Ok(());
        };
        let filtered: Vec<Value> = existing
            .into_iter()
            .filter(|entry| match entry {
                Value::Record(fields) => {
                    !matches!(fields.first(), Some(Value::Reference(id)) if *id == attr_id)
                }
                _ => true,
            })
            .collect();
        if filtered.is_empty() {
            stack.remove_component(ATTRIBUTE_MODIFIERS_COMP);
        } else {
            stack.set_component(ATTRIBUTE_MODIFIERS_COMP, Value::List(filtered));
        }
        Ok(())
    }

    fn clear_attribute_modifiers(&mut self, self_: Resource<WitItemStack>) -> wasmtime::Result<()> {
        let stack = self.get_item_stack_mut(&self_)?;
        stack.remove_component(ATTRIBUTE_MODIFIERS_COMP);
        Ok(())
    }

    fn get_lore(
        &mut self,
        self_: Resource<WitItemStack>,
    ) -> wasmtime::Result<Vec<Resource<TextComponent>>> {
        let lore_tags: Vec<Tag> = {
            let stack = self.get_item_stack(&self_)?;
            match stack.component(LORE_COMP) {
                Some(Value::List(items)) => items
                    .iter()
                    .filter_map(|v| match v {
                        Value::Nbt(tag) => Some(tag.clone()),
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            }
        };
        Ok(lore_tags
            .into_iter()
            .map(|tag| self.push_text(PluginText::from_nbt_tag(tag)))
            .collect())
    }

    fn set_lore(
        &mut self,
        self_: Resource<WitItemStack>,
        lore: Vec<Resource<TextComponent>>,
    ) -> wasmtime::Result<()> {
        let mut values = Vec::with_capacity(lore.len());
        for handle in lore {
            let text = self.take_text(handle)?;
            values.push(Value::Nbt(text.to_nbt()));
        }
        let stack = self.get_item_stack_mut(&self_)?;
        if values.is_empty() {
            stack.remove_component(LORE_COMP);
        } else {
            stack.set_component(LORE_COMP, Value::List(values));
        }
        Ok(())
    }

    fn add_lore(
        &mut self,
        self_: Resource<WitItemStack>,
        line: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let tag = self.take_text(line)?.to_nbt();
        let stack = self.get_item_stack_mut(&self_)?;
        let mut lines = match stack.component(LORE_COMP) {
            Some(Value::List(existing)) => existing.clone(),
            _ => Vec::new(),
        };
        lines.push(Value::Nbt(tag));
        stack.set_component(LORE_COMP, Value::List(lines));
        Ok(())
    }

    fn get_custom_name(
        &mut self,
        self_: Resource<WitItemStack>,
    ) -> wasmtime::Result<Option<Resource<TextComponent>>> {
        let name_tag = {
            let stack = self.get_item_stack(&self_)?;
            match stack.component(CUSTOM_NAME_COMP) {
                Some(Value::Nbt(tag)) => Some(tag.clone()),
                _ => None,
            }
        };
        Ok(name_tag.map(|tag| self.push_text(PluginText::from_nbt_tag(tag))))
    }

    fn set_custom_name(
        &mut self,
        self_: Resource<WitItemStack>,
        name: Option<Resource<TextComponent>>,
    ) -> wasmtime::Result<()> {
        let tag = match name {
            Some(handle) => Some(self.take_text(handle)?.to_nbt()),
            None => None,
        };
        let stack = self.get_item_stack_mut(&self_)?;
        match tag {
            Some(tag) => stack.set_component(CUSTOM_NAME_COMP, Value::Nbt(tag)),
            None => stack.remove_component(CUSTOM_NAME_COMP),
        }
        Ok(())
    }

    fn set_custom_data(
        &mut self,
        self_: Resource<WitItemStack>,
        namespace: String,
        key: String,
        value: NbtTree,
    ) -> wasmtime::Result<()> {
        let stored = stored_nbt_from_wit(value)?;
        let tag = tag_from_stored_nbt(&stored)?;
        let stack = self.get_item_stack_mut(&self_)?;
        mutate_custom_data(stack, |root| match root.get_mut(&namespace) {
            Some(Tag::Compound(ns_map)) => {
                ns_map.insert(key, tag);
            }
            _ => {
                let mut ns_map = Compound::new();
                ns_map.insert(key, tag);
                root.insert(namespace, Tag::Compound(ns_map));
            }
        });
        Ok(())
    }

    fn get_custom_data(
        &mut self,
        self_: Resource<WitItemStack>,
        namespace: String,
        key: String,
    ) -> wasmtime::Result<Option<NbtTree>> {
        let stack = self.get_item_stack(&self_)?;
        let Some(comp) = custom_data_compound(stack) else {
            return Ok(None);
        };
        let Some(Tag::Compound(ns_map)) = comp.get(&namespace) else {
            return Ok(None);
        };
        let Some(tag) = ns_map.get(&key) else {
            return Ok(None);
        };
        Ok(Some(wit_nbt_from_stored(stored_nbt_from_tag(tag))))
    }

    fn remove_custom_data(
        &mut self,
        self_: Resource<WitItemStack>,
        namespace: String,
        key: String,
    ) -> wasmtime::Result<()> {
        let stack = self.get_item_stack_mut(&self_)?;
        mutate_custom_data(stack, |root| {
            if let Some(Tag::Compound(ns_map)) = root.get_mut(&namespace) {
                ns_map.remove(&key);
                if ns_map.is_empty() {
                    root.remove(&namespace);
                }
            }
        });
        Ok(())
    }

    fn has_custom_data(
        &mut self,
        self_: Resource<WitItemStack>,
        namespace: String,
        key: String,
    ) -> wasmtime::Result<bool> {
        let stack = self.get_item_stack(&self_)?;
        Ok(custom_data_compound(stack)
            .and_then(|comp| match comp.get(&namespace) {
                Some(Tag::Compound(ns_map)) => ns_map.get(&key),
                _ => None,
            })
            .is_some())
    }

    fn get_components(
        &mut self,
        self_: Resource<WitItemStack>,
    ) -> wasmtime::Result<Vec<DataComponentValue>> {
        let stack = self.get_item_stack(&self_)?;
        let mut out = Vec::new();
        for component in ALL_DATA_COMPONENTS {
            let name = data_component_name(component);
            if let Some(id) = component_id(name)
                && let Some(val) = stack.component_by_id(id)
            {
                out.push(DataComponentValue {
                    component,
                    value: wire_component_bytes(id, val),
                });
            }
        }
        Ok(out)
    }

    fn set_component(
        &mut self,
        self_: Resource<WitItemStack>,
        component: DataComponent,
        value: Vec<u8>,
    ) -> wasmtime::Result<()> {
        let name = data_component_name(component);
        let id = component_id(name)
            .ok_or_else(|| wasmtime::format_err!("unknown data component '{name}'"))?;
        let decoded = read_component_bytes(id, &value)
            .map_err(|err| wasmtime::format_err!("invalid bytes for '{name}': {err:?}"))?;
        let stack = self.get_item_stack_mut(&self_)?;
        stack.apply_components(&Patch(vec![(id, Some(decoded))]));
        Ok(())
    }

    fn remove_component(
        &mut self,
        self_: Resource<WitItemStack>,
        component: DataComponent,
    ) -> wasmtime::Result<()> {
        let name = data_component_name(component);
        if component_id(name).is_none() {
            return Err(wasmtime::format_err!("unknown data component '{name}'"));
        }
        let stack = self.get_item_stack_mut(&self_)?;
        stack.remove_component(name);
        Ok(())
    }

    fn drop(&mut self, rep: Resource<WitItemStack>) -> wasmtime::Result<()> {
        let _ = self.item_stacks.remove(rep.rep());
        Ok(())
    }
}
