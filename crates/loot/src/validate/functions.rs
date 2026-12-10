use calcite_data::registry;
use crate::{ContextSource, FunctionKind, ItemEdit, LootFunction, NbtSource};

use super::conditions::optional_can_pass;
use super::numbers::{float, int};
use super::tables::entry;
use super::{ADDITIONAL_COST, ATTACKING_ENTITY, BLOCK_ENTITY, BLOCK_STATE, Checker, MODIFIERS, ORIGIN, Scope, TOOL, target_param};

const ENCHANTMENTS: &str = "minecraft:enchantment";

fn source_param(source: ContextSource) -> &'static str {
    match source {
        ContextSource::Entity(target) => target_param(target),
        ContextSource::BlockEntity => BLOCK_ENTITY,
        ContextSource::Tool => TOOL,
    }
}

fn params(kind: &FunctionKind) -> Vec<&'static str> {
    match kind {
        FunctionKind::ApplyBonus { .. } => vec![TOOL],
        FunctionKind::CopyState { .. } => vec![BLOCK_STATE],
        FunctionKind::CopyComponents { source, .. } | FunctionKind::CopyName(source) => vec![source_param(*source)],
        FunctionKind::FillPlayerHead(target) => vec![target_param(*target)],
        FunctionKind::EnchantedCountIncrease { .. } => vec![ATTACKING_ENTITY],
        FunctionKind::EnchantWithLevels { additional_cost: true, .. } | FunctionKind::EnchantRandomly { additional_cost: true, .. } => vec![ADDITIONAL_COST],
        FunctionKind::ExplorationMap { .. } => vec![ORIGIN],
        FunctionKind::SetName { entity: Some(target), .. } => vec![target_param(*target)],
        FunctionKind::Edit(edit) => match &**edit {
            ItemEdit::Lore { entity: Some(target), .. } => vec![target_param(*target)],
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

pub fn function(checker: &mut Checker<'_>, scope: &Scope, function: &LootFunction) {
    if let FunctionKind::Reference(id) = &function.kind {
        let data = checker.data;
        checker.reference(scope, MODIFIERS, id, |checker, scope| {
            if let Some((_, found)) = data.modifiers.iter().find(|(name, _)| **name == **id) {
                self::function(checker, scope, found);
            }
        });
        return;
    }
    if !optional_can_pass(checker, scope, function.condition.as_deref()) {
        return;
    }
    checker.uses(scope, &params(&function.kind));
    fields(checker, scope, &function.kind);
}

pub fn modifiers(checker: &mut Checker<'_>, scope: &Scope, functions: &[LootFunction]) {
    for found in functions {
        function(checker, &scope.field("modifier"), found);
    }
}

fn fields(checker: &mut Checker<'_>, scope: &Scope, kind: &FunctionKind) {
    match kind {
        FunctionKind::SetCount { count, .. } => int(checker, &scope.field("count"), count),
        FunctionKind::LimitCount { min, max } => {
            let limit = scope.field("limit");
            if let Some(min) = min {
                int(checker, &limit.field("min"), min);
            }
            if let Some(max) = max {
                int(checker, &limit.field("max"), max);
            }
        }
        FunctionKind::EnchantedCountIncrease { count, .. } => float(checker, &scope.field("count"), count),
        FunctionKind::SetOminousBottleAmplifier(amplifier) => int(checker, &scope.field("amplifier"), amplifier),
        FunctionKind::SetDamage { damage, .. } => float(checker, &scope.field("damage"), damage),
        FunctionKind::EnchantWithLevels { levels, .. } => int(checker, &scope.field("levels"), levels),
        FunctionKind::SetEnchantments { enchantments, .. } => {
            let names = registry(ENCHANTMENTS);
            for (enchantment, level) in enchantments {
                let name = names.and_then(|names| names.entries.get(*enchantment as usize)).copied().unwrap_or_default();
                int(checker, &scope.keyed("enchantments", name), level);
            }
        }
        FunctionKind::SetStewEffect(effects) => {
            for (index, (_, duration)) in effects.iter().enumerate() {
                int(checker, &scope.indexed("effects", index).field("duration"), duration);
            }
        }
        FunctionKind::Filtered { on_pass, on_fail, .. } => {
            if let Some(on_pass) = on_pass {
                function(checker, &scope.field("on_pass"), on_pass);
            }
            if let Some(on_fail) = on_fail {
                function(checker, &scope.field("on_fail"), on_fail);
            }
        }
        FunctionKind::Sequence(functions) => {
            let listed = scope.field("functions");
            for (index, found) in functions.iter().enumerate() {
                function(checker, &listed.index(index), found);
            }
        }
        FunctionKind::SetContents { entries, .. } => {
            for (index, found) in entries.iter().enumerate() {
                entry(checker, &scope.indexed("entries", index), found);
            }
        }
        FunctionKind::ModifyContents { modifier, .. } => function(checker, &scope.field("modifier"), modifier),
        FunctionKind::Edit(edit) => edit_fields(checker, scope, edit),
        FunctionKind::CopyCustomData { source: NbtSource::Context(source), .. } => checker.uses(&scope.field("source"), &[source_param(*source)]),
        _ => {}
    }
}

fn edit_fields(checker: &mut Checker<'_>, scope: &Scope, edit: &ItemEdit) {
    match edit {
        ItemEdit::CustomModelData(model) => {
            if let Some(floats) = &model.floats {
                for (index, value) in floats.values.iter().enumerate() {
                    float(checker, &scope.indexed("floats", index), value);
                }
            }
            if let Some(colors) = &model.colors {
                for (index, value) in colors.values.iter().enumerate() {
                    int(checker, &scope.indexed("colors", index), value);
                }
            }
        }
        ItemEdit::RandomDyes(count) => int(checker, &scope.field("number_of_dyes"), count),
        ItemEdit::Attributes { modifiers, .. } => {
            for (index, modifier) in modifiers.iter().enumerate() {
                float(checker, &scope.indexed("modifiers", index).field("amount"), &modifier.amount);
            }
        }
        _ => {}
    }
}
