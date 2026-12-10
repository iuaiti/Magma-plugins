use calcite_codec::json::{self, Members};
use calcite_codec::{DataResult, Either, Fields, either};
use crate::{EntityTarget, LootCondition, RangeTest};
use calcite_java::json::JsonElement;
use calcite_registries::codecs::level_values::decode_level_value;

use super::holders::{dispatch, element, identifier, owned_slice, owned, owned_str, tag_references, unported};
use super::numbers::{Number, float_provider, int_provider, provider};
use super::locations::{block_predicate, location};
use super::predicates::{damage_source_with, entity_predicate_with, tool_test};
use super::references::References;

const CONDITION_TYPES: &str = "minecraft:loot_condition_type";
const ENCHANTMENTS: &str = "minecraft:enchantment";
const PREDICATES: &str = "minecraft:predicate";
const WORLD_CLOCKS: &str = "minecraft:world_clock";

pub fn condition<'a>(input: &'a JsonElement, references: &References) -> DataResult<'a, LootCondition> {
    if let DataResult::Success(id) = identifier(input) {
        return references.refer(PREDICATES, &id).map(|()| LootCondition::Reference(owned_str(&id)));
    }
    direct_condition(input, references)
}

pub fn direct_condition<'a>(input: &'a JsonElement, references: &References) -> DataResult<'a, LootCondition> {
    dispatch(CONDITION_TYPES, input, |kind, members| typed(kind, members, references))
}

fn terms<'a>(input: &'a JsonElement, references: &References) -> DataResult<'a, Vec<LootCondition>> {
    let element = |term: &'a JsonElement| condition(term, references);
    match input {
        JsonElement::Array(_) => json::list(input, element),
        JsonElement::String(text) if text.starts_with('#') => tag_references(PREDICATES, input, references, LootCondition::Reference),
        single => element(single).map(|term| vec![term]),
    }
}

fn typed<'a>(kind: &str, members: &'a Members, references: &References) -> DataResult<'a, LootCondition> {
    match kind {
        "minecraft:survives_explosion" => DataResult::Success(LootCondition::SurvivesExplosion),
        "minecraft:killed_by_player" => DataResult::Success(LootCondition::KilledByPlayer),
        "minecraft:inverted" => json::field(members, "term", |term| condition(term, references)).map(|term| LootCondition::Inverted(owned(term))),
        "minecraft:all_of" => json::field(members, "terms", |list| terms(list, references)).map(|terms| LootCondition::AllOf(owned_slice(terms))),
        "minecraft:any_of" => json::field(members, "terms", |list| terms(list, references)).map(|terms| LootCondition::AnyOf(owned_slice(terms))),
        "minecraft:random_chance" => json::field(members, "chance", |chance| float_provider(chance, references)).map(LootCondition::RandomChance),
        "minecraft:random_chance_with_enchanted_bonus" => enchanted_bonus(members),
        "minecraft:table_bonus" => table_bonus(members),
        "minecraft:match_block" => block_predicate(members).map(|block| {
            if block.nbt.is_some() {
                references.reads_block_entity_data();
            }
            LootCondition::MatchBlock(block)
        }),
        "minecraft:match_tool" => json::optional_field(members, "predicate", tool_test).map(LootCondition::MatchTool),
        "minecraft:entity_properties" => entity_properties(members, references),
        "minecraft:damage_source_properties" => {
            json::optional_field(members, "predicate", |predicate| damage_source_with(predicate, references)).map(|predicate| LootCondition::DamageSource(predicate.map(owned)))
        }
        "minecraft:location_check" => location_check(members),
        "minecraft:weather_check" => {
            let mut fields = Fields::new();
            let raining = fields.take(json::optional_field(members, "raining", json::boolean));
            let thundering = fields.take(json::optional_field(members, "thundering", json::boolean));
            fields.finish(|| Some(LootCondition::Weather { raining: raining?, thundering: thundering? }))
        }
        "minecraft:int_value_check" => {
            let mut fields = Fields::new();
            let value = fields.take(json::field(members, "value", |value| int_provider(value, references)));
            let range = fields.take(json::field(members, "test", |test| range_test(test, references)));
            fields.finish(|| Some(LootCondition::IntValue { value: value?, range: range? }))
        }
        "minecraft:float_value_check" => {
            let mut fields = Fields::new();
            let value = fields.take(json::field(members, "value", |value| float_provider(value, references)));
            let range = fields.take(json::field(members, "test", |test| range_test(test, references)));
            fields.finish(|| Some(LootCondition::FloatValue { value: value?, range: range? }))
        }
        "minecraft:enchantment_active_check" => json::field(members, "active", json::boolean).map(LootCondition::EnchantmentActive),
        "minecraft:entity_scores" => {
            references.reads_score_name();
            let mut fields = Fields::new();
            let scores = fields.take(json::field(members, "scores", |map| json::unbounded_map(map, |range| range_test(range, references))));
            let target = fields.take(json::field(members, "entity", entity_target));
            fields.finish(|| {
                let scores = scores?.into_iter().map(|(name, range)| (owned_str(&name), range)).collect();
                Some(LootCondition::EntityScores { target: target?, scores })
            })
        }
        "minecraft:time_check" => {
            let mut fields = Fields::new();
            let clock = fields.take(json::field(members, "clock", |clock| element(WORLD_CLOCKS, clock)));
            let period = fields.take(json::optional_field(members, "period", json::long));
            let range = fields.take(json::field(members, "value", |value| range_test(value, references)));
            fields.finish(|| Some(LootCondition::TimeCheck { clock: clock?, period: period?, range: range? }))
        }
        "minecraft:environment_attribute_check" => json::field(members, "attribute", calcite_registries::decode_attribute).flat_map(|attribute| {
            json::field(members, "value", move |value| calcite_registries::decode_attribute_value(attribute, value)).map(move |value| LootCondition::EnvironmentAttribute { attribute, value })
        }),
        other => unported("loot condition", other),
    }
}

fn enchantment(input: &JsonElement) -> DataResult<'_, u32> {
    element(ENCHANTMENTS, input)
}

fn enchanted_bonus(members: &Members) -> DataResult<'_, LootCondition> {
    let mut fields = Fields::new();
    let unenchanted = fields.take(json::field(members, "unenchanted_chance", |chance| json::float_range(chance, 0.0, 1.0)));
    let enchanted = fields.take(json::field(members, "enchanted_chance", decode_level_value));
    let enchantment = fields.take(json::field(members, "enchantment", enchantment));
    fields.finish(|| {
        Some(LootCondition::RandomChanceWithEnchantedBonus { enchantment: enchantment?, unenchanted: unenchanted?, enchanted: enchanted? })
    })
}

fn table_bonus(members: &Members) -> DataResult<'_, LootCondition> {
    let mut fields = Fields::new();
    let enchantment = fields.take(json::field(members, "enchantment", enchantment));
    let chances = fields.take(json::field(members, "chances", |list| {
        calcite_codec::json::list(list, json::float).flat_map(|chances| {
            if chances.is_empty() { DataResult::fixed("List must have contents") } else { DataResult::Success(chances) }
        })
    }));
    fields.finish(|| Some(LootCondition::TableBonus { enchantment: enchantment?, chances: owned_slice(chances?) }))
}

pub const ENTITY_TARGETS: [(&str, EntityTarget); 6] = [
    ("this", EntityTarget::This),
    ("attacker", EntityTarget::Attacker),
    ("direct_attacker", EntityTarget::DirectAttacker),
    ("attacking_player", EntityTarget::AttackingPlayer),
    ("target_entity", EntityTarget::TargetEntity),
    ("interacting_entity", EntityTarget::InteractingEntity),
];

pub fn entity_target(input: &JsonElement) -> DataResult<'_, EntityTarget> {
    json::string(input).flat_map(|name| match ENTITY_TARGETS.iter().find(|(known, _)| *known == name) {
        Some((_, target)) => DataResult::Success(*target),
        None => {
            let name = name.to_owned();
            DataResult::error(move || format!("Unknown element name: {name}"))
        }
    })
}

fn entity_properties<'a>(members: &'a Members, references: &References) -> DataResult<'a, LootCondition> {
    let mut fields = Fields::new();
    let predicate = fields.take(json::optional_field(members, "predicate", |predicate| entity_predicate_with(predicate, references)));
    let target = fields.take(json::field(members, "entity", entity_target));
    fields.finish(|| Some((predicate?, target?))).flat_map(|(predicate, target)| match predicate {
        None => DataResult::Success(LootCondition::EntityUnchecked(target)),
        Some(predicate) if target == EntityTarget::This && is_empty(&predicate) => DataResult::Success(LootCondition::EntityPresent),
        Some(predicate) => DataResult::Success(LootCondition::Entity { target, predicate: owned(predicate) }),
    })
}

fn is_empty(predicate: &crate::EntityPredicate) -> bool {
    predicate.types.is_none()
        && predicate.mainhand.is_none()
        && predicate.head.is_none()
        && predicate.distance.is_none()
        && predicate.vehicle.is_none()
        && predicate.sheep_sheared.is_none()
        && predicate.cube_size.is_none()
        && predicate.raider.is_none()
        && predicate.fishing_hook.is_none()
        && predicate.components.is_empty()
        && predicate.parts.is_empty()
}

fn location_check(members: &Members) -> DataResult<'_, LootCondition> {
    let mut fields = Fields::new();
    let test = fields.take(json::optional_field(members, "predicate", location));
    let mut offset = |key: &'static str| fields.take(json::optional_field(members, key, json::int)).map(|value| value.unwrap_or(0));
    let (x, y, z) = (offset("offsetX"), offset("offsetY"), offset("offsetZ"));
    fields.finish(|| Some(LootCondition::Location { offset: [x?, y?, z?], test: test?.map(owned) }))
}

fn range_test<'a, T: Number>(input: &'a JsonElement, references: &References) -> DataResult<'a, RangeTest<T>> {
    let line = || {
        json::map(input).flat_map(|members| {
            let mut fields = Fields::new();
            let min = fields.take(json::optional_field(members, "min", |value| provider(value, references)));
            let max = fields.take(json::optional_field(members, "max", |value| provider(value, references)));
            fields.finish(|| Some(RangeTest::Line { min: min?, max: max? }))
        })
    };
    either(provider(input, references), line).map(|found| match found {
        Either::Left(point) => RangeTest::Point(point),
        Either::Right(line) => line,
    })
}
