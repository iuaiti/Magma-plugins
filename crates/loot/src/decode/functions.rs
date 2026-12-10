use calcite_codec::json::{self, Members};
use calcite_codec::{DataResult, Either, Fields, either};
use crate::{BonusFormula, FunctionKind, LootFunction, NameTarget};
use calcite_java::json::JsonElement;

use super::conditions::condition;
use super::context_functions;
use super::item_edits::item_edit;
use super::function_kinds::{custom_data, exploration_map, filtered, set_components, set_enchantments, set_name, set_stew_effect};
use super::holders::{by_name, dispatch, element, holder_set, identifier, item, owned_slice, owned, owned_str, tag_key, tag_references};
use super::numbers::{float_provider, int_provider};
use super::references::References;

const FUNCTION_TYPES: &str = "minecraft:loot_function_type";
const MODIFIERS: &str = "minecraft:item_modifier";
const ENCHANTMENTS: &str = "minecraft:enchantment";

pub fn modifier<'a>(input: &'a JsonElement, references: &References) -> DataResult<'a, LootFunction> {
    match identifier(input) {
        DataResult::Success(id) => reference(id, references),
        DataResult::Error(..) => direct_function(input, references),
    }
}

pub fn direct_function<'a>(input: &'a JsonElement, references: &References) -> DataResult<'a, LootFunction> {
    either(typed_function(input, references), || inline_sequence(input, references)).map(|found| match found {
        Either::Left(function) => function,
        Either::Right(functions) => LootFunction { condition: None, kind: FunctionKind::Sequence(owned_slice(functions)) },
    })
}

fn inline_sequence<'a>(input: &'a JsonElement, references: &References) -> DataResult<'a, Vec<LootFunction>> {
    let direct = || {
        either(json::list(input, |entry| listed(entry, references)), || listed(input, references)).map(|found| match found {
            Either::Left(functions) => functions,
            Either::Right(single) => vec![single],
        })
    };
    either(tag_key(input), direct).flat_map(|found| match found {
        Either::Left(_) => tag_references(MODIFIERS, input, references, |name| LootFunction { condition: None, kind: FunctionKind::Reference(name) }),
        Either::Right(functions) => DataResult::Success(functions),
    })
}

fn reference<'a>(id: String, references: &References) -> DataResult<'a, LootFunction> {
    references.refer(MODIFIERS, &id).map(|()| LootFunction { condition: None, kind: FunctionKind::Reference(owned_str(&id)) })
}

fn listed<'a>(input: &'a JsonElement, references: &References) -> DataResult<'a, LootFunction> {
    match identifier(input) {
        DataResult::Success(id) => reference(id, references),
        DataResult::Error(..) => typed_function(input, references),
    }
}

pub fn typed_function<'a>(input: &'a JsonElement, references: &References) -> DataResult<'a, LootFunction> {
    dispatch(FUNCTION_TYPES, input, |kind, members| {
        let mut fields = Fields::new();
        let condition = fields.take(json::optional_field(members, "condition", |term| condition(term, references)));
        let kind = fields.take(function_kind(kind, members, references));
        fields.finish(|| Some(LootFunction { condition: condition?.map(owned), kind: kind? }))
    })
}

fn function_kind<'a>(kind: &str, members: &'a Members, references: &References) -> DataResult<'a, FunctionKind> {
    match kind {
        "minecraft:set_count" => {
            let mut fields = Fields::new();
            let count = fields.take(json::field(members, "count", |value| int_provider(value, references)));
            let add = fields.take(json::optional_field(members, "add", json::boolean));
            fields.finish(|| Some(FunctionKind::SetCount { count: count?, add: add?.unwrap_or(false) }))
        }
        "minecraft:explosion_decay" => DataResult::Success(FunctionKind::ExplosionDecay),
        "minecraft:limit_count" => json::field(members, "limit", |limit| {
            json::map(limit).flat_map(|bounds| {
                let mut fields = Fields::new();
                let min = fields.take(json::optional_field(bounds, "min", |value| int_provider(value, references)));
                let max = fields.take(json::optional_field(bounds, "max", |value| int_provider(value, references)));
                fields.finish(|| Some(FunctionKind::LimitCount { min: min?, max: max? }))
            })
        }),
        "minecraft:apply_bonus" => apply_bonus(members),
        "minecraft:copy_state" => copy_state(members),
        "minecraft:copy_components" => context_functions::copy_components(members),
        "minecraft:copy_name" => context_functions::copy_name(members),
        "minecraft:copy_custom_data" => context_functions::copy_custom_data(members, references),
        "minecraft:fill_player_head" => context_functions::fill_player_head(members),
        "minecraft:set_contents" => context_functions::set_contents(members, references),
        "minecraft:modify_contents" => context_functions::modify_contents(members, references),
        "minecraft:enchanted_count_increase" => {
            let mut fields = Fields::new();
            let enchantment = fields.take(json::field(members, "enchantment", |entry| element(ENCHANTMENTS, entry)));
            let count = fields.take(json::field(members, "count", |value| float_provider(value, references)));
            let limit = fields.take(json::optional_field(members, "limit", json::int));
            fields.finish(|| Some(FunctionKind::EnchantedCountIncrease { enchantment: enchantment?, count: count?, limit: limit?.unwrap_or(0) }))
        }
        "minecraft:furnace_smelt" => json::optional_field(members, "use_input_count", json::boolean)
            .map(|whole| FunctionKind::FurnaceSmelt { use_input_count: whole.unwrap_or(true) }),
        "minecraft:set_potion" => json::field(members, "id", |id| by_name("minecraft:potion", id)).map(FunctionKind::SetPotion),
        "minecraft:set_damage" => {
            let mut fields = Fields::new();
            let damage = fields.take(json::field(members, "damage", |value| float_provider(value, references)));
            let add = fields.take(json::optional_field(members, "add", json::boolean));
            fields.finish(|| Some(FunctionKind::SetDamage { damage: damage?, add: add?.unwrap_or(false) }))
        }
        "minecraft:enchant_with_levels" => enchant_with_levels(members, references),
        "minecraft:set_ominous_bottle_amplifier" => json::field(members, "amplifier", |value| int_provider(value, references)).map(FunctionKind::SetOminousBottleAmplifier),
        "minecraft:enchant_randomly" => {
            let mut fields = Fields::new();
            let options = fields.take(json::optional_field(members, "options", |options| {
                holder_set(ENCHANTMENTS, options, |entry| element(ENCHANTMENTS, entry))
            }));
            let only_compatible = fields.take(json::optional_field(members, "only_compatible", json::boolean));
            let additional_cost = fields.take(json::optional_field(members, "include_additional_cost_component", json::boolean));
            fields.finish(|| {
                Some(FunctionKind::EnchantRandomly {
                    options: options?.map(owned_slice),
                    only_compatible: only_compatible?.unwrap_or(true),
                    additional_cost: additional_cost?.unwrap_or(false),
                })
            })
        }
        "minecraft:set_enchantments" => set_enchantments(members, references),
        "minecraft:set_instrument" => json::field(members, "options", |options| {
            holder_set("minecraft:instrument", options, |entry| element("minecraft:instrument", entry))
        })
        .map(|options| FunctionKind::SetInstrument(owned_slice(options))),
        "minecraft:set_name" => set_name(members, references),
        "minecraft:set_stew_effect" => set_stew_effect(members, references),
        "minecraft:filtered" => filtered(members, references),
        "minecraft:discard" => DataResult::Success(FunctionKind::Discard),
        "minecraft:set_components" => set_components(members),
        "minecraft:exploration_map" => exploration_map(members),
        "minecraft:set_item" => json::field(members, "item", item).map(FunctionKind::SetItem),
        "minecraft:set_custom_data" => json::field(members, "tag", custom_data).map(|tag| FunctionKind::SetCustomData(owned(tag))),
        "minecraft:sequence" => json::field(members, "functions", |list| json::list(list, |entry| listed(entry, references)))
            .map(|functions| FunctionKind::Sequence(owned_slice(functions))),
        other => item_edit(other, members, references),
    }
}

fn apply_bonus(members: &Members) -> DataResult<'_, FunctionKind> {
    let mut fields = Fields::new();
    let enchantment = fields.take(json::field(members, "enchantment", |entry| element(ENCHANTMENTS, entry)));
    let formula = fields.take(json::field(members, "formula", identifier).flat_map(|formula| bonus_formula(formula, members)));
    fields.finish(|| Some(FunctionKind::ApplyBonus { enchantment: enchantment?, formula: formula? }))
}

fn bonus_formula(formula: String, members: &Members) -> DataResult<'_, BonusFormula> {
    let parameters = || json::field(members, "parameters", json::map);
    match formula.as_str() {
        "minecraft:ore_drops" => DataResult::Success(BonusFormula::OreDrops),
        "minecraft:uniform_bonus_count" => parameters()
            .flat_map(|parameters| json::field(parameters, "bonusMultiplier", json::int))
            .map(BonusFormula::UniformBonusCount),
        "minecraft:binomial_with_bonus_count" => parameters().flat_map(|parameters| {
            let mut fields = Fields::new();
            let extra = fields.take(json::field(parameters, "extra", json::int));
            let probability = fields.take(json::field(parameters, "probability", json::float));
            fields.finish(|| Some(BonusFormula::BinomialWithBonusCount { extra: extra?, probability: probability? }))
        }),
        _ => DataResult::error(move || format!("No formula type with id: '{formula}'")),
    }
}

fn copy_state(members: &Members) -> DataResult<'_, FunctionKind> {
    let mut fields = Fields::new();
    let block = fields.take(json::field(members, "block", |block| by_name("minecraft:block", block)));
    let properties = fields.take(json::field(members, "properties", |list| json::list(list, |name| json::string(name).map(owned_str))));
    fields.finish(|| Some(FunctionKind::CopyState { block: block? as u16, properties: owned_slice(properties?) }))
}

fn enchant_with_levels<'a>(members: &'a Members, references: &References) -> DataResult<'a, FunctionKind> {
    let mut fields = Fields::new();
    let levels = fields.take(json::field(members, "levels", |value| int_provider(value, references)));
    let options = fields.take(json::optional_field(members, "options", |options| holder_set(ENCHANTMENTS, options, |entry| element(ENCHANTMENTS, entry))));
    let additional_cost = fields.take(json::optional_field(members, "include_additional_cost_component", json::boolean));
    fields.finish(|| {
        Some(FunctionKind::EnchantWithLevels { levels: levels?, options: options?.map(owned_slice), additional_cost: additional_cost?.unwrap_or(false) })
    })
}

pub fn name_target(input: &JsonElement) -> DataResult<'_, NameTarget> {
    json::string(input).flat_map(|name| match name {
        "custom_name" => DataResult::Success(NameTarget::CustomName),
        "item_name" => DataResult::Success(NameTarget::ItemName),
        other => {
            let other = other.to_owned();
            DataResult::error(move || format!("Unknown element name: {other}"))
        }
    })
}
