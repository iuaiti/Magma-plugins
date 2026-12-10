mod effects;
mod hits;
pub(crate) mod json;
pub(crate) mod locations;
mod values;

use calcite_data::{ChargingSounds, EnchantmentAttributes, EnchantmentRules};

use crate::codecs::enchantment::ENCHANTMENT;
use crate::encode::encode;
use crate::inline;
use crate::load::LoadedRegistry;
use json::{Json, get, holder_set, leak, list, members, name, number, text};

const SLOT_GROUPS: [&str; 11] = ["any", "mainhand", "offhand", "hand", "feet", "legs", "chest", "head", "armor", "body", "saddle"];
const ITEMS: &str = "minecraft:item";

pub fn enchantments(registry: &LoadedRegistry) -> Vec<(EnchantmentRules, EnchantmentAttributes)> {
    registry
        .entries
        .iter()
        .map(|entry| {
            let file = inline::json(&encode(&ENCHANTMENT, &entry.value));
            (rules(&file, entry.value.at(0).nbt().clone()), attributes(&file))
        })
        .collect()
}

fn cost(file: &Json, key: &str) -> (i32, i32) {
    let cost = get(file, key).unwrap_or(&Json::Null);
    let int = |field: &str| get(cost, field).and_then(number).unwrap_or(0.0) as i32;
    (int("base"), int("per_level_above_first"))
}

fn rules(file: &Json, description: calcite_nbt::Tag) -> EnchantmentRules {
    let int = |key: &str| get(file, key).and_then(number).unwrap_or(0.0) as i32;
    EnchantmentRules {
        description,
        max_level: int("max_level"),
        weight: int("weight"),
        anvil_cost: int("anvil_cost"),
        min_cost: cost(file, "min_cost"),
        max_cost: cost(file, "max_cost"),
        supported_items: holder_set(get(file, "supported_items").unwrap_or(&Json::Null), ITEMS),
        primary_items: get(file, "primary_items").map(|items| holder_set(items, ITEMS)),
        exclusive_set: get(file, "exclusive_set").map_or(calcite_data::HolderSet::Direct(&[]), |set| holder_set(set, "minecraft:enchantment")),
    }
}

pub fn component<'a>(file: &'a Json, component: &str) -> Option<&'a Json> {
    get(file, "effects").and_then(|effects| get(effects, component))
}

pub fn entries<'a>(file: &'a Json, kind: &str) -> &'a [Json] {
    component(file, kind).map_or(&[][..], list)
}

fn charging_sounds(sounds: &Json) -> ChargingSounds {
    let sound = |stage: &str| get(sounds, stage).and_then(effects::sound_holder);
    ChargingSounds { start: sound("start"), mid: sound("mid"), end: sound("end") }
}

fn attributes(file: &Json) -> EnchantmentAttributes {
    let slots = get(file, "slots").map_or(&[][..], list).iter().filter_map(|group| SLOT_GROUPS.iter().position(|known| Some(*known) == text(group)).map(|slot| slot as u8));
    let kinds = get(file, "effects").map_or(&[][..], members).iter().map(|(kind, _)| name(kind));
    EnchantmentAttributes {
        slots: leak(slots.collect()),
        effect_kinds: leak(kinds.collect()),
        effects: leak(entries(file, "minecraft:attributes").iter().filter_map(locations::attribute_effect).collect()),
        values: leak(values::value_effects(file)),
        projectile_spawned: leak(entries(file, "minecraft:projectile_spawned").iter().map(hits::conditional).collect()),
        charging_sounds: leak(entries(file, "minecraft:crossbow_charging_sounds").iter().map(charging_sounds).collect()),
        trident_sounds: leak(entries(file, "minecraft:trident_sound").iter().filter_map(effects::sound_holder).collect()),
        post_attack: leak(entries(file, "minecraft:post_attack").iter().map(hits::targeted).collect()),
        hit_block: leak(entries(file, "minecraft:hit_block").iter().map(hits::conditional).collect()),
        post_piercing_attack: leak(entries(file, "minecraft:post_piercing_attack").iter().map(hits::conditional).collect()),
        damage_immunity: leak(entries(file, "minecraft:damage_immunity").iter().map(|entry| values::requirement(get(entry, "requirements"))).collect()),
        location_changed: locations::located(entries(file, "minecraft:location_changed")),
        tick: locations::located(entries(file, "minecraft:tick")),
    }
}
