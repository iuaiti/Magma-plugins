use calcite_data::{AttributeEffect, LocationCondition, LocationEffect, LocationPart};

use super::effects::{entity_effects, values};
use super::json::{Json, boolean, get, id, kind, leak, leak_one, level_value, list, loot_requirement, members, name, number, text};

const OPERATIONS: [&str; 3] = ["add_value", "add_multiplied_base", "add_multiplied_total"];

pub fn attribute_effect(effect: &Json) -> Option<AttributeEffect> {
    let attribute = id("minecraft:attribute", get(effect, "attribute").and_then(text)?)? as usize;
    let operation = OPERATIONS.iter().position(|known| Some(*known) == get(effect, "operation").and_then(text))? as u8;
    Some(AttributeEffect { attribute, id: name(get(effect, "id").and_then(text)?), amount: values(effect, "amount"), operation })
}

fn entity_part(key: &str, value: &Json, out: &mut Vec<LocationCondition>) -> Option<()> {
    match key {
        "minecraft:flags" => {
            for (flag, expected) in members(value) {
                out.push(match (flag.as_str(), boolean(expected)?) {
                    ("is_on_ground", expected) => LocationCondition::OnGround(expected),
                    ("is_flying", expected) => LocationCondition::Flying(expected),
                    _ => return None,
                });
            }
        }
        "minecraft:vehicle" if members(value).is_empty() => out.push(LocationCondition::InVehicle),
        "minecraft:movement_affected_by" => {
            let block = get(value, "block").filter(|block| members(block).len() == 1 && members(value).len() == 1)?;
            let tag = get(block, "blocks").and_then(text).and_then(|blocks| blocks.strip_prefix('#'))?;
            out.push(LocationCondition::AffectedBy(name(tag)));
        }
        "minecraft:movement" => {
            let speed = get(value, "horizontal_speed").filter(|bounds| members(value).len() == 1 && members(bounds).len() == 1)?;
            out.push(LocationCondition::HorizontalSpeedAtLeast(get(speed, "min").and_then(number)?));
        }
        "minecraft:periodic_tick" => out.push(LocationCondition::EveryTicks(number(value)? as i32)),
        _ => return None,
    }
    Some(())
}

fn fast(requirement: &Json) -> Option<LocationCondition> {
    let terms = |key: &str| leak(get(requirement, key).map_or(&[][..], list).iter().map(condition).collect());
    Some(match kind(requirement)? {
        "minecraft:all_of" => LocationCondition::All(terms("terms")),
        "minecraft:any_of" => LocationCondition::Any(terms("terms")),
        "minecraft:inverted" => LocationCondition::Not(leak_one(condition(get(requirement, "term")?))),
        "minecraft:enchantment_active_check" => LocationCondition::Active(get(requirement, "active").and_then(boolean)?),
        "minecraft:random_chance" => {
            let chance = get(requirement, "chance")?;
            match kind(chance) {
                None => LocationCondition::Chance(level_value(chance)),
                Some("minecraft:enchantment_level") => LocationCondition::Chance(values(chance, "amount")),
                Some(_) => return None,
            }
        }
        "minecraft:entity_properties" if get(requirement, "entity").and_then(text) == Some("this") => {
            let mut parts = Vec::new();
            for (key, value) in members(get(requirement, "predicate")?) {
                entity_part(key, value, &mut parts)?;
            }
            LocationCondition::All(leak(parts))
        }
        _ => return None,
    })
}

fn condition(requirement: &Json) -> LocationCondition {
    fast(requirement).unwrap_or_else(|| LocationCondition::Loot(loot_requirement(requirement)))
}

fn parts(effect: &Json, out: &mut Vec<LocationPart>) {
    match kind(effect) {
        Some("minecraft:all_of") => {
            for inner in get(effect, "effects").map_or(&[][..], list) {
                parts(inner, out);
            }
        }
        Some("minecraft:attribute") => out.extend(attribute_effect(effect).map(LocationPart::Attribute)),
        _ => {
            let mut effects = Vec::new();
            entity_effects(effect, &mut effects);
            out.extend(effects.into_iter().map(LocationPart::Entity));
        }
    }
}

pub fn effect_of(entry: &Json) -> &Json {
    get(entry, "effect").unwrap_or(&Json::Null)
}

pub fn located(entries: &[Json]) -> &'static [LocationEffect] {
    let effects: Vec<&Json> = entries.iter().map(effect_of).collect();
    located_among(entries, &effects)
}

pub fn located_among(entries: &[Json], effects: &[&Json]) -> &'static [LocationEffect] {
    leak(
        entries
            .iter()
            .map(|entry| {
                let requirement = get(entry, "requirements").map_or(LocationCondition::All(&[]), condition);
                let effect = effect_of(entry);
                let mut list = Vec::new();
                parts(effect, &mut list);
                let key = effects.iter().position(|other| *other == effect).unwrap_or_default();
                LocationEffect { requirement, parts: leak(list), key }
            })
            .collect(),
    )
}
