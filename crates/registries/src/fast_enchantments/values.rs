use calcite_data::{DamageTag, EntityMatch, Subject, ValueEffect, ValueOp, ValueRequirement, damage_tag_bit};

use super::component;
use super::effects::values;
use super::json::{Json, boolean, get, holder_set, id, kind, leak, list, loot_requirement, members, name, text};

const ITEMS: &str = "minecraft:item";
const EQUIPMENT_DROPS: &str = "minecraft:equipment_drops";
const VALUE_KINDS: [&str; 19] = [
    "minecraft:damage_protection",
    "minecraft:damage",
    "minecraft:smash_damage_per_fallen_block",
    "minecraft:knockback",
    "minecraft:armor_effectiveness",
    "minecraft:item_damage",
    EQUIPMENT_DROPS,
    "minecraft:ammo_use",
    "minecraft:projectile_piercing",
    "minecraft:projectile_spread",
    "minecraft:projectile_count",
    "minecraft:trident_return_acceleration",
    "minecraft:fishing_time_reduction",
    "minecraft:fishing_luck_bonus",
    "minecraft:block_experience",
    "minecraft:mob_experience",
    "minecraft:repair_with_xp",
    "minecraft:crossbow_charge_time",
    "minecraft:trident_spin_attack_strength",
];

fn only<'a>(predicate: &'a Json, key: &str) -> Option<&'a Json> {
    match members(predicate) {
        [(only, value)] if only == key => Some(value),
        _ => None,
    }
}

fn subject(entity: &str) -> Option<Subject> {
    match entity {
        "this" => Some(Subject::This),
        "attacker" => Some(Subject::Attacker),
        "direct_attacker" => Some(Subject::DirectAttacker),
        _ => None,
    }
}

fn entity_match(entity_type: &str) -> Option<EntityMatch> {
    match entity_type.strip_prefix('#') {
        Some(tag) => Some(EntityMatch::Tag(name(tag))),
        None => id("minecraft:entity_type", entity_type).map(EntityMatch::Type),
    }
}

fn tag_test(test: &Json) -> Option<(DamageTag, bool)> {
    let tag = get(test, "id").and_then(text)?.strip_prefix("#minecraft:")?;
    Some((damage_tag_bit(tag)?, get(test, "expected").and_then(boolean)?))
}

fn fast_requirement(requirement: &Json) -> Option<ValueRequirement> {
    let predicate = || get(requirement, "predicate");
    Some(match kind(requirement)? {
        "minecraft:match_tool" => ValueRequirement::Tool { items: holder_set(only(predicate()?, "items")?, ITEMS), inverted: false },
        "minecraft:inverted" => match fast_requirement(get(requirement, "term")?)? {
            ValueRequirement::Tool { items, inverted } => ValueRequirement::Tool { items, inverted: !inverted },
            _ => return None,
        },
        "minecraft:entity_properties" => ValueRequirement::Entity {
            subject: subject(get(requirement, "entity").and_then(text)?)?,
            matches: entity_match(text(only(predicate()?, "minecraft:entity_type")?)?)?,
        },
        "minecraft:damage_source_properties" => {
            let tests: Option<Vec<(DamageTag, bool)>> = list(only(predicate()?, "tags")?).iter().map(tag_test).collect();
            ValueRequirement::DamageTags(leak(tests?))
        }
        _ => return None,
    })
}

pub fn requirement(condition: Option<&Json>) -> ValueRequirement {
    match condition {
        None => ValueRequirement::None,
        Some(condition) => fast_requirement(condition).unwrap_or_else(|| ValueRequirement::Loot(loot_requirement(condition))),
    }
}

fn value_op(effect: &Json) -> Option<ValueOp> {
    Some(match kind(effect)? {
        "minecraft:add" => ValueOp::Add(values(effect, "value")),
        "minecraft:set" => ValueOp::Set(values(effect, "value")),
        "minecraft:multiply" => ValueOp::Multiply(values(effect, "factor")),
        "minecraft:exponential" => ValueOp::Exponential { base: values(effect, "base"), exponent: values(effect, "exponent") },
        "minecraft:remove_binomial" => ValueOp::RemoveBinomial(values(effect, "chance")),
        "minecraft:all_of" => {
            let ops: Option<Vec<ValueOp>> = get(effect, "effects").map_or(&[][..], list).iter().map(value_op).collect();
            ValueOp::AllOf(leak(ops?))
        }
        _ => return None,
    })
}

fn value_effect(value_kind: &'static str, effect: &Json, condition: Option<&Json>, on_victim: bool) -> Option<ValueEffect> {
    Some(ValueEffect { kind: value_kind, op: value_op(effect)?, requirement: requirement(condition), on_victim })
}

pub fn value_effects(file: &Json) -> Vec<ValueEffect> {
    let mut found = Vec::new();
    for value_kind in VALUE_KINDS {
        let Some(entry) = component(file, value_kind) else {
            continue;
        };
        match entry.elements() {
            Some(conditionals) => {
                found.extend(conditionals.iter().filter_map(|conditional| {
                    let on_victim = get(conditional, "enchanted").and_then(text) == Some("victim");
                    value_effect(value_kind, get(conditional, "effect")?, get(conditional, "requirements"), on_victim)
                }));
            }
            None => found.extend(value_effect(value_kind, entry, None, false)),
        }
    }
    found
}
