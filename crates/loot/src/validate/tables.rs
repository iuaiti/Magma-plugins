use crate::{EntryKind, LootEntry, LootPool, LootTable, NestedTable};

use super::conditions::optional_can_pass;
use super::functions::modifiers;
use super::numbers::{float, int};
use super::{Checker, Scope, TABLES};

pub fn table(checker: &mut Checker<'_>, scope: &Scope, table: &LootTable) {
    for (index, found) in table.pools.iter().enumerate() {
        pool(checker, &scope.indexed("pools", index), found);
    }
    modifiers(checker, scope, &table.modifier);
}

fn pool(checker: &mut Checker<'_>, scope: &Scope, pool: &LootPool) {
    if !optional_can_pass(checker, scope, pool.condition.as_deref()) {
        return;
    }
    modifiers(checker, scope, &pool.modifier);
    for (index, found) in pool.entries.iter().enumerate() {
        entry(checker, &scope.indexed("entries", index), found);
    }
    int(checker, &scope.field("rolls"), &pool.rolls);
    float(checker, &scope.field("bonus_rolls"), &pool.bonus_rolls);
}

pub fn entry(checker: &mut Checker<'_>, scope: &Scope, entry: &LootEntry) {
    if optional_can_pass(checker, scope, entry.condition.as_deref()) {
        modifiers(checker, scope, &entry.modifier);
    }
    if !matches!(entry.kind, EntryKind::Alternatives(_) | EntryKind::Sequence(_) | EntryKind::Group(_)) {
        modifiers(checker, scope, &entry.modifier);
    }
    match &entry.kind {
        EntryKind::Alternatives(children) => {
            composite(checker, scope, children);
            if children.iter().take(children.len().saturating_sub(1)).any(|child| child.condition.is_none()) {
                checker.warn(scope, "Unreachable entry!".to_owned());
            }
        }
        EntryKind::Sequence(children) | EntryKind::Group(children) => composite(checker, scope, children),
        EntryKind::Tables { tables, .. } => {
            for (index, nested) in tables.iter().enumerate() {
                let scope = scope.field("value").index(index);
                match nested {
                    NestedTable::Named(id) => {
                        let data = checker.data;
                        checker.reference(&scope, TABLES, id, |checker, scope| {
                            if let Some(found) = data.tables.iter().find(|found| *found.name == **id) {
                                table(checker, scope, found);
                            }
                        });
                    }
                    NestedTable::Inline(inline) => table(checker, &scope, inline),
                }
            }
        }
        EntryKind::Slots(source) => super::slots::holder(checker, &scope.field("slot_source"), source),
        EntryKind::Item(_) | EntryKind::Dynamic(_) | EntryKind::Tag { .. } | EntryKind::Empty => {}
    }
}

fn composite(checker: &mut Checker<'_>, scope: &Scope, children: &[LootEntry]) {
    if children.is_empty() {
        checker.warn(scope, "Empty children list".to_owned());
    }
    for (index, child) in children.iter().enumerate() {
        entry(checker, &scope.indexed("children", index), child);
    }
}
